import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type MutableRefObject } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import {
  resolveCardExpressionSprite,
  THEATER_LOREBOOK_POSITION_OPTIONS,
  theaterApi,
  type TheaterCharacterCard,
  type TheaterLorebookEntry,
  type TheaterLorebookHitTrace,
  type TheaterLorebookPosition,
  type TheaterRegexScript,
  type TheaterSession,
  type TheaterSessionSummary,
  type TheaterWorldbook,
} from "../../../Service/theaterApi";
import { GrimoireButton } from "../../Grimoire/GrimoireControls";
import { Select } from "../../ui/select";
import { confirmTheaterAction } from "../theaterConfirmStore";
import {
  assetBadgeToneClass,
  buildScopePillDescriptor,
  classifyTheaterWorldbook,
  WORLDBOOK_SCOPE_QUICK_OPTIONS,
  worldbookMatchesCardLinks,
} from "../theaterAssetBadges";
import { makeClientId, POS_LABEL } from "./codexHelpers";
import {
  fetchFullCardCached,
  getCachedFullCard,
  stripHiddenCbsComments,
  TheaterCardBioModal,
} from "../overlays/TheaterCardBioModal";
import type {
  CodexHydrationBridge,
  CodexSharedTabProps,
  TheaterCodexWorldbookJump,
} from "./codexTypes";

export interface WorldbooksTabProps extends CodexSharedTabProps {
  worldbooks: TheaterWorldbook[];
  cards: TheaterCharacterCard[];
  sessions: TheaterSessionSummary[];
  cardWorldbookPrefs: Record<string, string[]>;
  globalRegexScripts: TheaterRegexScript[];
  activeSession: TheaterSession | null;
  activeCard: TheaterCharacterCard | null;
  onSessionUpdated?: (session: TheaterSession) => void;
  selectedWbKey: string;
  onSelectedWbKeyChange: (nextKey: string) => void;
  proseMonoMode: boolean;
  setProseMonoMode: React.Dispatch<React.SetStateAction<boolean>>;
  wbScrollMapRef: MutableRefObject<Map<string, number>>;
  hydration: CodexHydrationBridge;
  initialWorldbookSeed: { id: number; name: string; content: string } | null;
  initialWorldbookJump: TheaterCodexWorldbookJump | null;
  lastConsumedWorldbookSeedIdRef: MutableRefObject<number>;
  lastConsumedWorldbookJumpNonceRef: MutableRefObject<number>;
  onOpenGlobalRegex: () => void;
}

export default function WorldbooksTab({
  ui,
  isDarkCodex,
  busy,
  setBusy,
  setNotice,
  showFlash,
  reloadAll,
  onReportDirty,
  worldbooks,
  cards,
  sessions,
  cardWorldbookPrefs,
  globalRegexScripts,
  activeSession,
  activeCard,
  onSessionUpdated,
  selectedWbKey,
  onSelectedWbKeyChange,
  proseMonoMode,
  setProseMonoMode,
  wbScrollMapRef,
  hydration,
  initialWorldbookSeed,
  initialWorldbookJump,
  lastConsumedWorldbookSeedIdRef,
  lastConsumedWorldbookJumpNonceRef,
  onOpenGlobalRegex,
}: WorldbooksTabProps) {
  const { cardBg, inputCls, selectTone, proseTextareaCls, btnInk, checkCls } = ui;

  const [wbDraft, setWbDraft] = useState<TheaterWorldbook | null>(null);
  const [cardLoreDraft, setCardLoreDraft] = useState<TheaterLorebookEntry[]>([]);
  const [selectedEntryId, setSelectedEntryId] = useState<string>("");
  const [wbTestInput, setWbTestInput] = useState("");
  const [wbTestHits, setWbTestHits] = useState<TheaterLorebookHitTrace[] | null>(null);
  const [wbFilterQuery, setWbFilterQuery] = useState<string>("");
  const [wbCategoryFilter, setWbCategoryFilter] = useState<
    "all" | "general" | "card_bound" | "model_patch" | "gvu_plugin"
  >("all");
  const [entrySearch, setEntrySearch] = useState<string>("");
  const [entryStatusFilter, setEntryStatusFilter] = useState<
    "all" | "constant" | "triggered" | "disabled"
  >("all");

  const wbImportRef = useRef<HTMLInputElement | null>(null);
  const wbTextareaRef = useRef<HTMLTextAreaElement | null>(null);
  const pendingJumpEntryRef = useRef<{ wbKey: string; entryId: string; entryName?: string } | null>(
    null,
  );
  const lastLoadedWbRef = useRef<{ key: string; json: string } | null>(null);
  const wbDirtyRef = useRef(false);
  const [hydratedCardsById, setHydratedCardsById] = useState<
    Record<string, TheaterCharacterCard>
  >({});
  const [hydratingCardId, setHydratingCardId] = useState<string | null>(null);
  const cardHydratingIdsRef = useRef<Set<string>>(new Set());
  const [bioStripExpanded, setBioStripExpanded] = useState<boolean>(false);
  const [bioStripLoading, setBioStripLoading] = useState<boolean>(false);
  const [bioModalCard, setBioModalCard] = useState<TheaterCharacterCard | null>(null);

  const hydrateSlimCard = useCallback(
    (cardId: string) => {
      if (!cardId || cardHydratingIdsRef.current.has(cardId)) return;
      cardHydratingIdsRef.current.add(cardId);
      setHydratingCardId(cardId);
      theaterApi
        .getCard(cardId)
        .then((fullCard) => {
          if (!hydration.isCodexMountedRef.current) return;
          const normalized: TheaterCharacterCard = {
            ...fullCard,
            isSummary: false,
            lorebookCount: fullCard.lorebookCount ?? fullCard.lorebook?.length ?? 0,
          };
          setHydratedCardsById((prev) => ({ ...prev, [normalized.id]: normalized }));
        })
        .catch((err) => {
          if (hydration.isCodexMountedRef.current) {
            setNotice(`按需加载角色卡内嵌世界书失败：${String(err)}`);
          }
        })
        .finally(() => {
          cardHydratingIdsRef.current.delete(cardId);
          if (hydration.isCodexMountedRef.current) {
            setHydratingCardId((prev) => (prev === cardId ? null : prev));
          }
        });
    },
    [hydration.isCodexMountedRef, setNotice],
  );

  const effectiveActiveCard = useMemo(() => {
    if (!activeCard) return null;
    if (!activeCard.isSummary) return activeCard;
    const hydrated = hydratedCardsById[activeCard.id];
    if (hydrated && !hydrated.isSummary) return hydrated;
    return activeCard;
  }, [activeCard, hydratedCardsById]);

  const draftWbClassification = useMemo(() => {
    if (selectedWbKey.startsWith("card:") || !wbDraft) return null;
    return classifyTheaterWorldbook(wbDraft, globalRegexScripts, {
      cards,
      cardWorldbookPrefs,
      sessions,
    });
  }, [selectedWbKey, wbDraft, globalRegexScripts, cards, cardWorldbookPrefs, sessions]);

  const bioStripTargetCard = useMemo(() => {
    let base: TheaterCharacterCard | null = null;
    if (selectedWbKey.startsWith("card:")) {
      base = effectiveActiveCard;
    } else if (draftWbClassification && draftWbClassification.cardBinding.boundCards.length > 0) {
      const boundIds = draftWbClassification.cardBinding.boundCards.map((bc) => bc.id);
      if (effectiveActiveCard && boundIds.includes(effectiveActiveCard.id)) {
        base = effectiveActiveCard;
      } else {
        base = cards.find((c) => boundIds.includes(c.id)) ?? null;
      }
    }
    if (!base) return null;
    if (base.isSummary === false) return base;
    return hydratedCardsById[base.id] ?? getCachedFullCard(base.id) ?? base;
  }, [selectedWbKey, effectiveActiveCard, draftWbClassification, cards, hydratedCardsById]);

  useEffect(() => {
    setBioStripExpanded(false);
    setBioStripLoading(false);
  }, [selectedWbKey, bioStripTargetCard?.id]);

  const handleToggleBioStrip = () => {
    const nextExpanded = !bioStripExpanded;
    setBioStripExpanded(nextExpanded);
    if (nextExpanded && bioStripTargetCard && bioStripTargetCard.isSummary) {
      setBioStripLoading(true);
      void fetchFullCardCached(bioStripTargetCard.id, bioStripTargetCard)
        .then((full) => {
          if (!hydration.isCodexMountedRef.current) return;
          setHydratedCardsById((prev) => ({ ...prev, [full.id]: full }));
        })
        .catch((err) => {
          if (hydration.isCodexMountedRef.current) {
            setNotice(`按需读取角色卡简介失败：${String(err)}`);
          }
        })
        .finally(() => {
          if (hydration.isCodexMountedRef.current) {
            setBioStripLoading(false);
          }
        });
    }
  };

  const isEditingCardLore = selectedWbKey.startsWith("card:") && Boolean(effectiveActiveCard);
  const isCardLoreHydrating = Boolean(
    isEditingCardLore &&
      (effectiveActiveCard?.isSummary || hydratingCardId === effectiveActiveCard?.id),
  );
  const isSelectedWbHydrating = Boolean(
    isCardLoreHydrating ||
      (!isEditingCardLore &&
        (wbDraft?.slim ||
          (selectedWbKey &&
            !selectedWbKey.startsWith("card:") &&
            hydration.hydratingWbId === selectedWbKey))),
  );

  const savedSelectedWb = useMemo(
    () =>
      !isEditingCardLore && wbDraft?.id
        ? (worldbooks.find((w) => w.id === wbDraft.id) ?? null)
        : null,
    [isEditingCardLore, wbDraft?.id, worldbooks],
  );

  const wbDirty = useMemo(() => {
    if (isSelectedWbHydrating) return false;
    if (isEditingCardLore && effectiveActiveCard && !effectiveActiveCard.isSummary) {
      return JSON.stringify(cardLoreDraft) !== JSON.stringify(effectiveActiveCard.lorebook ?? []);
    }
    if (wbDraft && savedSelectedWb && !wbDraft.slim && !savedSelectedWb.slim) {
      return JSON.stringify(wbDraft) !== JSON.stringify(savedSelectedWb);
    }
    return false;
  }, [
    isSelectedWbHydrating,
    isEditingCardLore,
    effectiveActiveCard,
    cardLoreDraft,
    wbDraft,
    savedSelectedWb,
  ]);
  wbDirtyRef.current = wbDirty;

  useEffect(() => {
    onReportDirty?.({ dirty: wbDirty, label: "世界书" });
  }, [wbDirty, onReportDirty]);

  useEffect(() => {
    return () => {
      onReportDirty?.({ dirty: false, label: "世界书" });
    };
  }, [onReportDirty]);

  const setSelectedWbKey = (nextKey: string) => {
    if (nextKey === selectedWbKey) return;
    const applySwitch = () => {
      lastLoadedWbRef.current = null;
      onSelectedWbKeyChange(nextKey);
    };
    if (wbDirtyRef.current) {
      void confirmTheaterAction({
        title: "放弃世界书修改？",
        message: "当前世界书存在未保存的修改，切换世界书将放弃这些修改。确定切换？",
        confirmLabel: "确定切换",
        cancelLabel: "继续编辑",
      }).then((ok) => {
        if (ok) applySwitch();
      });
      return;
    }
    applySwitch();
  };

  // Consume external jump request (e.g. clicking a worldbook gloss term in prose)
  useEffect(() => {
    if (
      !initialWorldbookJump ||
      initialWorldbookJump.nonce === lastConsumedWorldbookJumpNonceRef.current
    ) {
      return;
    }
    const cardKey = effectiveActiveCard ? `card:${effectiveActiveCard.id}` : "";
    const requestedKey = initialWorldbookJump.worldbookKey?.trim() || "";
    const targetNameLower = initialWorldbookJump.entryName?.trim().toLowerCase() || "";
    const findMatch = (entries: TheaterLorebookEntry[]): TheaterLorebookEntry | undefined => {
      if (initialWorldbookJump.entryId) {
        const byId = entries.find((e) => e.id === initialWorldbookJump.entryId);
        if (byId) return byId;
      }
      if (targetNameLower) {
        return entries.find(
          (e) =>
            (e.name ?? "").trim().toLowerCase() === targetNameLower ||
            (e.keys ?? []).some((k) => k.trim().toLowerCase() === targetNameLower),
        );
      }
      return undefined;
    };

    let resolvedWbKey = "";
    let resolvedEntryId = "";
    if (requestedKey && requestedKey === cardKey && effectiveActiveCard) {
      const hit = findMatch(effectiveActiveCard.lorebook ?? []);
      resolvedWbKey = cardKey;
      resolvedEntryId = hit?.id ?? effectiveActiveCard.lorebook?.[0]?.id ?? "";
    } else if (requestedKey) {
      const wb = worldbooks.find((w) => w.id === requestedKey);
      if (wb) {
        const hit = findMatch(wb.entries ?? []);
        resolvedWbKey = wb.id;
        resolvedEntryId = hit?.id ?? wb.entries?.[0]?.id ?? "";
      }
    }
    if (!resolvedWbKey) {
      if (effectiveActiveCard && cardKey) {
        const hit = findMatch(effectiveActiveCard.lorebook ?? []);
        if (hit) {
          resolvedWbKey = cardKey;
          resolvedEntryId = hit.id;
        }
      }
      if (!resolvedWbKey) {
        for (const wb of worldbooks) {
          const hit = findMatch(wb.entries ?? []);
          if (hit) {
            resolvedWbKey = wb.id;
            resolvedEntryId = hit.id;
            break;
          }
        }
      }
    }

    lastConsumedWorldbookJumpNonceRef.current = initialWorldbookJump.nonce;
    setWbFilterQuery("");
    if (resolvedWbKey) {
      if (resolvedEntryId || initialWorldbookJump.entryId || initialWorldbookJump.entryName) {
        pendingJumpEntryRef.current = {
          wbKey: resolvedWbKey,
          entryId: resolvedEntryId || initialWorldbookJump.entryId || "",
          entryName: initialWorldbookJump.entryName,
        };
      }
      lastLoadedWbRef.current = null;
      onSelectedWbKeyChange(resolvedWbKey);
      if (resolvedEntryId) {
        setSelectedEntryId(resolvedEntryId);
      }
    }
  }, [initialWorldbookJump, activeCard, worldbooks]);

  // Consume external excerpt seed request
  useEffect(() => {
    if (!initialWorldbookSeed || initialWorldbookSeed.id === lastConsumedWorldbookSeedIdRef.current) {
      return;
    }
    const targetCardKey = activeCard ? `card:${activeCard.id}` : "";
    const firstWb = worldbooks[0];
    if (!targetCardKey && !firstWb) return;

    lastConsumedWorldbookSeedIdRef.current = initialWorldbookSeed.id;
    const entryId = makeClientId("lore");
    const cleanName = initialWorldbookSeed.name.trim().slice(0, 24) || "摘录词条";
    const entry: TheaterLorebookEntry = {
      id: entryId,
      name: cleanName,
      keys: [cleanName],
      secondaryKeys: [],
      content: initialWorldbookSeed.content,
      priority: 10,
      order: 100,
      position: "after_char",
      depth: 4,
      role: "system",
      enabled: true,
      constant: false,
      selective: false,
      useRegex: false,
      recursive: true,
      preventRecursion: false,
      caseSensitive: false,
      matchWholeWords: false,
      scanDepth: null,
    };

    if (targetCardKey && effectiveActiveCard) {
      onSelectedWbKeyChange(targetCardKey);
      if (effectiveActiveCard.isSummary) {
        void theaterApi
          .getCard(effectiveActiveCard.id)
          .then((fullCard) => {
            if (!hydration.isCodexMountedRef.current) return;
            const normalized: TheaterCharacterCard = {
              ...fullCard,
              isSummary: false,
              lorebookCount: fullCard.lorebookCount ?? fullCard.lorebook?.length ?? 0,
            };
            setHydratedCardsById((prev) => ({ ...prev, [normalized.id]: normalized }));
            const nextList = [...(normalized.lorebook ?? []), entry];
            lastLoadedWbRef.current = {
              key: targetCardKey,
              json: JSON.stringify(normalized.lorebook ?? []),
            };
            setCardLoreDraft(nextList);
            setSelectedEntryId(entryId);
            setNotice(`已带入摘录词条「${cleanName}」，调整关键词后点击保存即可生效`);
          })
          .catch((err) => {
            if (hydration.isCodexMountedRef.current) {
              setNotice(`加载角色卡内嵌世界书失败，无法带入摘录词条：${String(err)}`);
            }
          });
      } else {
        const nextList = [...(effectiveActiveCard.lorebook ?? []), entry];
        lastLoadedWbRef.current = {
          key: targetCardKey,
          json: JSON.stringify(effectiveActiveCard.lorebook ?? []),
        };
        setCardLoreDraft(nextList);
        setSelectedEntryId(entryId);
        setNotice(`已带入摘录词条「${cleanName}」，调整关键词后点击保存即可生效`);
      }
    } else if (firstWb) {
      onSelectedWbKeyChange(firstWb.id);
      if (firstWb.slim) {
        void theaterApi
          .getWorldbook(firstWb.id)
          .then((fullWb) => {
            if (!hydration.isCodexMountedRef.current) return;
            const normalized: TheaterWorldbook = {
              ...fullWb,
              slim: false,
              entryCount: fullWb.entryCount ?? fullWb.entries.length,
            };
            hydration.mergeHydratedWorldbookIntoSnapshot(normalized);
            lastLoadedWbRef.current = { key: normalized.id, json: JSON.stringify(normalized) };
            setWbDraft({
              ...JSON.parse(JSON.stringify(normalized)),
              entries: [...(normalized.entries ?? []), entry],
            });
            setSelectedEntryId(entryId);
            setNotice(`已带入摘录词条「${cleanName}」，调整关键词后点击保存即可生效`);
          })
          .catch((err) => {
            if (hydration.isCodexMountedRef.current) {
              setNotice(`加载世界书失败，无法带入摘录词条：${String(err)}`);
            }
          });
      } else {
        lastLoadedWbRef.current = { key: firstWb.id, json: JSON.stringify(firstWb) };
        setWbDraft({
          ...JSON.parse(JSON.stringify(firstWb)),
          entries: [...(firstWb.entries ?? []), entry],
        });
        setSelectedEntryId(entryId);
        setNotice(`已带入摘录词条「${cleanName}」，调整关键词后点击保存即可生效`);
      }
    }
  }, [initialWorldbookSeed, activeCard, worldbooks]);

  // Sync selected worldbook / card lorebook draft without wiping unsaved edits on snapshot refresh
  useEffect(() => {
    const cardKey = effectiveActiveCard ? `card:${effectiveActiveCard.id}` : "";
    if (!selectedWbKey) {
      const cardLoreCount = effectiveActiveCard?.isSummary
        ? (effectiveActiveCard.lorebookCount ?? effectiveActiveCard.lorebook.length)
        : (effectiveActiveCard?.lorebook?.length ?? 0);
      if (cardKey && cardLoreCount > 0) {
        onSelectedWbKeyChange(cardKey);
      } else if (worldbooks.length > 0) {
        onSelectedWbKeyChange(worldbooks[0].id);
      } else if (cardKey) {
        onSelectedWbKeyChange(cardKey);
      }
      return;
    }
    if (selectedWbKey.startsWith("card:") && effectiveActiveCard) {
      setWbDraft(null);
      if (effectiveActiveCard.isSummary) {
        hydrateSlimCard(effectiveActiveCard.id);
        return;
      }
      const sourceJson = JSON.stringify(effectiveActiveCard.lorebook ?? []);
      const sameLoaded = lastLoadedWbRef.current?.key === selectedWbKey;
      if (sameLoaded) {
        if (wbDirtyRef.current) return;
        if (lastLoadedWbRef.current?.json === sourceJson) return;
      }
      lastLoadedWbRef.current = { key: selectedWbKey, json: sourceJson };
      const cloned: TheaterLorebookEntry[] = JSON.parse(sourceJson);
      setCardLoreDraft(cloned);
      const pending = pendingJumpEntryRef.current;
      if (pending && pending.wbKey === selectedWbKey) {
        const targetNameLower = (pending.entryName ?? "").trim().toLowerCase();
        const matchedEntry =
          (pending.entryId && cloned.find((e) => e.id === pending.entryId)) ||
          (targetNameLower
            ? cloned.find(
                (e) =>
                  (e.name ?? "").trim().toLowerCase() === targetNameLower ||
                  (e.keys ?? []).some((k) => k.trim().toLowerCase() === targetNameLower),
              )
            : undefined);
        pendingJumpEntryRef.current = null;
        setSelectedEntryId(matchedEntry?.id ?? cloned[0]?.id ?? "");
      } else if (!selectedEntryId || !cloned.some((e) => e.id === selectedEntryId)) {
        setSelectedEntryId(cloned[0]?.id ?? "");
      }
    } else {
      const wb = worldbooks.find((w) => w.id === selectedWbKey);
      if (wb) {
        if (wb.slim) {
          hydration.hydrateSlimWorldbook(wb.id);
        }
        const sourceJson = JSON.stringify(wb);
        const sameLoaded =
          lastLoadedWbRef.current?.key === wb.id && wbDraft?.id === wb.id;
        if (sameLoaded) {
          if (wbDirtyRef.current && !wbDraft?.slim) return;
          if (lastLoadedWbRef.current?.json === sourceJson) return;
        }
        lastLoadedWbRef.current = { key: wb.id, json: sourceJson };
        const cloned: TheaterWorldbook = JSON.parse(sourceJson);
        setWbDraft(cloned);
        const pending = pendingJumpEntryRef.current;
        if (pending && pending.wbKey === selectedWbKey && !cloned.slim) {
          const targetNameLower = (pending.entryName ?? "").trim().toLowerCase();
          const matchedEntry =
            (pending.entryId && cloned.entries.find((e) => e.id === pending.entryId)) ||
            (targetNameLower
              ? cloned.entries.find(
                  (e) =>
                    (e.name ?? "").trim().toLowerCase() === targetNameLower ||
                    (e.keys ?? []).some((k) => k.trim().toLowerCase() === targetNameLower),
                )
              : undefined);
          pendingJumpEntryRef.current = null;
          setSelectedEntryId(matchedEntry?.id ?? cloned.entries[0]?.id ?? "");
        } else if (!selectedEntryId || !cloned.entries.some((e) => e.id === selectedEntryId)) {
          setSelectedEntryId(cloned.entries[0]?.id ?? "");
        }
      } else if (worldbooks.length > 0) {
        onSelectedWbKeyChange(worldbooks[0].id);
      } else if (cardKey) {
        onSelectedWbKeyChange(cardKey);
      } else {
        setWbDraft(null);
      }
    }
  }, [selectedWbKey, worldbooks, effectiveActiveCard, hydrateSlimCard]);

  useEffect(() => {
    setEntrySearch("");
    setEntryStatusFilter("all");
  }, [selectedWbKey]);

  const currentEntries = isEditingCardLore ? cardLoreDraft : (wbDraft?.entries ?? []);
  const filteredEntries = useMemo(() => {
    const q = entrySearch.trim().toLowerCase();
    return currentEntries.filter((e) => {
      if (entryStatusFilter === "constant" && (e.enabled === false || !e.constant)) {
        return false;
      }
      if (entryStatusFilter === "triggered" && (e.enabled === false || Boolean(e.constant))) {
        return false;
      }
      if (entryStatusFilter === "disabled" && e.enabled !== false) {
        return false;
      }
      if (!q) return true;
      return (
        (e.name ?? "").toLowerCase().includes(q) ||
        (e.keys ?? []).some((k) => k.toLowerCase().includes(q)) ||
        (e.secondaryKeys ?? []).some((k) => k.toLowerCase().includes(q)) ||
        (e.content ?? "").toLowerCase().includes(q)
      );
    });
  }, [currentEntries, entrySearch, entryStatusFilter]);
  const activeEntry = currentEntries.find((e) => e.id === selectedEntryId) ?? null;

  const activeWbEntryScrollKey =
    selectedWbKey && activeEntry ? `${selectedWbKey}:${activeEntry.id}` : "";

  useLayoutEffect(() => {
    const el = wbTextareaRef.current;
    if (!el || !activeWbEntryScrollKey) return;
    el.scrollTop = wbScrollMapRef.current.get(activeWbEntryScrollKey) ?? 0;
  }, [activeWbEntryScrollKey, wbScrollMapRef]);

  const updateEntryById = (entryId: string, patch: Partial<TheaterLorebookEntry>) => {
    if (!entryId || isSelectedWbHydrating) return;
    if (isEditingCardLore) {
      if (!effectiveActiveCard || effectiveActiveCard.isSummary) return;
      setCardLoreDraft((prev) =>
        prev.map((e) => (e.id === entryId ? { ...e, ...patch } : e)),
      );
    } else {
      setWbDraft((prev) =>
        prev && !prev.slim
          ? {
              ...prev,
              entries: prev.entries.map((e) => (e.id === entryId ? { ...e, ...patch } : e)),
            }
          : prev,
      );
    }
  };

  const updateActiveEntry = (patch: Partial<TheaterLorebookEntry>) => {
    if (!selectedEntryId) return;
    updateEntryById(selectedEntryId, patch);
  };

  const addLoreEntry = () => {
    if (isSelectedWbHydrating) return;
    const entry: TheaterLorebookEntry = {
      id: makeClientId("lore"),
      name: "新词条",
      keys: [],
      secondaryKeys: [],
      content: "",
      priority: 10,
      order: 100,
      position: "after_char",
      depth: 4,
      role: "system",
      enabled: true,
      constant: false,
      selective: false,
      useRegex: false,
      recursive: true,
      preventRecursion: false,
      caseSensitive: false,
      matchWholeWords: false,
      scanDepth: null,
    };
    if (isEditingCardLore) {
      setCardLoreDraft((prev) => [...prev, entry]);
    } else {
      setWbDraft((prev) => (prev ? { ...prev, entries: [...prev.entries, entry] } : prev));
    }
    setSelectedEntryId(entry.id);
  };

  const deleteLoreEntry = (entryId: string) => {
    if (isSelectedWbHydrating) return;
    if (isEditingCardLore) {
      setCardLoreDraft((prev) => prev.filter((e) => e.id !== entryId));
    } else {
      setWbDraft((prev) =>
        prev ? { ...prev, entries: prev.entries.filter((e) => e.id !== entryId) } : prev,
      );
    }
    if (selectedEntryId === entryId) {
      setSelectedEntryId("");
    }
  };

  const handleSaveWorldbook = async () => {
    if (
      isEditingCardLore &&
      (!effectiveActiveCard ||
        effectiveActiveCard.isSummary ||
        hydratingCardId === effectiveActiveCard.id)
    ) {
      showFlash("角色卡内嵌世界书正在加载中，请稍候再保存");
      return;
    }
    if (!isEditingCardLore && (!wbDraft || wbDraft.slim || hydration.hydratingWbId === wbDraft.id)) {
      showFlash("世界书词条正在加载中，请稍候再保存");
      return;
    }
    setBusy(true);
    try {
      if (isEditingCardLore && effectiveActiveCard) {
        await theaterApi.updateCardLorebook(effectiveActiveCard.id, cardLoreDraft);
        const savedLoreJson = JSON.stringify(cardLoreDraft);
        lastLoadedWbRef.current = {
          key: `card:${effectiveActiveCard.id}`,
          json: savedLoreJson,
        };
        setHydratedCardsById((prev) => ({
          ...prev,
          [effectiveActiveCard.id]: {
            ...effectiveActiveCard,
            isSummary: false,
            lorebook: JSON.parse(savedLoreJson),
            lorebookCount: cardLoreDraft.length,
          },
        }));
        await reloadAll();
        showFlash(`已保存「${effectiveActiveCard.name}」卡片内嵌世界书（${cardLoreDraft.length} 条）`);
      } else if (wbDraft) {
        const saved = await theaterApi.saveWorldbook(wbDraft);
        const normalizedSaved: TheaterWorldbook = {
          ...saved,
          slim: false,
          entryCount: saved.entryCount ?? saved.entries?.length ?? 0,
        };
        hydration.mergeHydratedWorldbookIntoSnapshot(normalizedSaved);
        const savedJson = JSON.stringify(normalizedSaved);
        lastLoadedWbRef.current = { key: normalizedSaved.id, json: savedJson };
        setWbDraft(JSON.parse(savedJson));
        onSelectedWbKeyChange(normalizedSaved.id);
        await reloadAll();
        showFlash(`已保存世界书「${normalizedSaved.name}」（${normalizedSaved.entries.length} 条）`);
      }
    } catch (err) {
      showFlash(`保存世界书失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleCreateWorldbook = async () => {
    setBusy(true);
    try {
      const saved = await theaterApi.saveWorldbook({
        id: "",
        name: "新编世界书典籍",
        description: "自定义世界观与词条设定",
        enabledGlobally: false,
        useSemantic: false,
        scanDepth: 8,
        maxEntries: 32,
        maxChars: 24000,
        entries: [],
        updatedAt: "",
      });
      lastLoadedWbRef.current = null;
      onSelectedWbKeyChange(saved.id);
      await reloadAll();
      showFlash(`已创建世界书「${saved.name}」`);
    } catch (err) {
      showFlash(`创建失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleImportWorldbookFile = async (file: File) => {
    setBusy(true);
    try {
      const text = await file.text();
      const baseName = file.name.replace(/\.json$/i, "");
      const imported = await theaterApi.importWorldbook(text, baseName);
      lastLoadedWbRef.current = null;
      onSelectedWbKeyChange(imported.id);
      await reloadAll();
      showFlash(`已导入世界书「${imported.name}」（共 ${imported.entries.length} 条词条）`);
    } catch (err) {
      showFlash(`导入世界书失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleExportWorldbook = async (wbId: string, name: string) => {
    try {
      const { contentJson } = await theaterApi.exportWorldbook(wbId);
      const blob = new Blob([contentJson], { type: "application/json;charset=utf-8" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `${name || "worldbook"}.json`;
      a.click();
      URL.revokeObjectURL(url);
      showFlash(`已导出世界书 JSON：「${name}」`);
    } catch (err) {
      showFlash(`导出失败：${String(err)}`);
    }
  };

  const handleDeleteWorldbook = async (wbId: string) => {
    setBusy(true);
    try {
      await theaterApi.deleteWorldbook(wbId);
      lastLoadedWbRef.current = null;
      onSelectedWbKeyChange("");
      await reloadAll();
      showFlash("已删除世界书");
    } catch (err) {
      showFlash(`删除失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleToggleSessionWorldbook = async (wbId: string) => {
    if (!activeSession) return;
    const current = new Set(activeSession.worldbookIds ?? []);
    if (current.has(wbId)) {
      current.delete(wbId);
    } else {
      current.add(wbId);
    }
    setBusy(true);
    try {
      const updated = await theaterApi.updateSettings(activeSession.id, {
        worldbookIds: Array.from(current),
      });
      onSessionUpdated?.(updated);
      await reloadAll();
    } catch (err) {
      showFlash(`更新挂载失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleTestWorldbook = async () => {
    if (!selectedWbKey || !wbTestInput.trim()) return;
    setBusy(true);
    try {
      const hits = await theaterApi.testWorldbook(selectedWbKey, wbTestInput.trim());
      setWbTestHits(hits);
    } catch (err) {
      showFlash(`测试触发失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleToggleLinkedGvuRegexes = async (linkedIds: string[], enable: boolean) => {
    if (linkedIds.length === 0) return;
    setBusy(true);
    try {
      const idSet = new Set(linkedIds);
      const targets = globalRegexScripts.filter((rx) => idSet.has(rx.id));
      for (const rx of targets) {
        if (rx.enabled !== enable) {
          await theaterApi.saveRegexScript({ ...rx, enabled: enable });
        }
      }
      await reloadAll();
      showFlash(
        enable
          ? `已一键启用 ${targets.length} 条配套全局 [GVU] 正则`
          : `已一键停用 ${targets.length} 条配套全局 [GVU] 正则`,
      );
    } catch (err) {
      showFlash(`批量切换配套正则失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-y-auto p-3.5 md:overflow-hidden md:grid-cols-[268px_minmax(0,1fr)]">
      <input
        ref={wbImportRef}
        type="file"
        accept=".json,application/json"
        className="hidden"
        onChange={(e) => {
          const f = e.target.files?.[0];
          if (f) void handleImportWorldbookFile(f);
          e.target.value = "";
        }}
      />

      {/* Left worldbook shelf */}
      <div className={`${cardBg} flex min-h-0 flex-col p-2.5`}>
        <div className="mb-2 flex items-center gap-2">
          <GrimoireButton
            variant="parchment"
            size="sm"
            onClick={handleCreateWorldbook}
            disabled={busy}
            className="flex-1"
          >
            + 新建
          </GrimoireButton>
          <GrimoireButton
            variant="seal"
            size="sm"
            onClick={() => wbImportRef.current?.click()}
            disabled={busy}
            className="flex-1"
          >
            导入 JSON
          </GrimoireButton>
        </div>

        <div className="mb-2">
          <input
            type="search"
            value={wbFilterQuery}
            onChange={(e) => setWbFilterQuery(e.target.value)}
            placeholder="筛选世界书名称或专用标记…"
            aria-label="筛选世界书"
            className={`${inputCls} !py-1.5 text-[12.5px]`}
          />
        </div>

        <div className="mb-2 flex flex-wrap gap-1.5">
          {(
            [
              ["all", "全部"],
              ["card_bound", "🔗 绑卡"],
              ["general", "通用"],
              ["model_patch", "模型补丁"],
              ["gvu_plugin", "GVU插件"],
            ] as const
          ).map(([key, label]) => (
            <button
              key={key}
              type="button"
              onClick={() => setWbCategoryFilter(key)}
              className={`rounded-full border px-2 py-0.5 text-[11.5px] transition-colors cursor-pointer ${
                wbCategoryFilter === key
                  ? "border-[#9E3B49]/55 bg-[#F8E9E4] font-medium text-[#862D3A]"
                  : "border-[#DFCFAF] bg-[#FBF6EA]/70 text-[#7A6347] hover:border-[#C5A265]"
              }`}
            >
              {label}
            </button>
          ))}
        </div>

        <div className="min-h-0 flex-1 space-y-1.5 overflow-y-auto pr-0.5">
          {activeCard &&
            (wbCategoryFilter === "all" || wbCategoryFilter === "card_bound") &&
            (!wbFilterQuery.trim() ||
              `${activeCard.name} 内嵌世界书 随卡内置`
                .toLowerCase()
                .includes(wbFilterQuery.trim().toLowerCase())) &&
            (() => {
              const embeddedPill = buildScopePillDescriptor("embedded");
              return (
                <button
                  type="button"
                  onClick={() => setSelectedWbKey(`card:${activeCard.id}`)}
                  className={`w-full rounded-[8px] border px-2.5 py-2 text-left transition-colors cursor-pointer ${
                    selectedWbKey === `card:${activeCard.id}`
                      ? "border-[#9C3B3B] bg-[#F4E3D7]/70"
                      : "border-[#38487E]/30 bg-[#F7F9FD] hover:border-[#38487E]/55"
                  }`}
                >
                  <div className="flex items-center justify-between gap-1.5">
                    <span className="truncate text-[13px] font-medium text-[#2C2116]">
                      {activeCard.name}
                    </span>
                    <span className="shrink-0 text-[12px] text-[#836F54]">
                      {activeCard.isSummary
                        ? (activeCard.lorebookCount ?? activeCard.lorebook.length)
                        : activeCard.lorebook.length}{" "}
                      条
                    </span>
                  </div>
                  <div className="mt-1.5 flex flex-wrap items-center justify-between gap-1">
                    <span
                      title={embeddedPill.title}
                      className={`rounded-full border px-2 py-0.5 text-[11.5px] font-medium ${assetBadgeToneClass(
                        embeddedPill.tone,
                      )}`}
                    >
                      {embeddedPill.label}
                    </span>
                    <span className="text-[11.5px] text-[#6E5C49]">随角色卡自动激活</span>
                  </div>
                </button>
              );
            })()}

          {(() => {
            const q = wbFilterQuery.trim().toLowerCase();
            const wbBindingCtx = { cards, cardWorldbookPrefs, sessions };
            const visibleWbs = worldbooks.filter((wb) => {
              const wbCls = classifyTheaterWorldbook(wb, globalRegexScripts, wbBindingCtx);
              if (wbCategoryFilter === "general" && (wbCls.isDedicated || wbCls.isCardBound)) {
                return false;
              }
              if (wbCategoryFilter === "card_bound") {
                if (!wbCls.isCardBound && wbCls.category !== "card_bound") return false;
              } else if (
                wbCategoryFilter !== "all" &&
                wbCategoryFilter !== "general" &&
                wbCls.category !== wbCategoryFilter
              ) {
                return false;
              }
              if (!q) return true;
              const hay = [
                wb.name,
                wbCls.effectiveScopeTag,
                ...wbCls.cardBinding.boundCards.map((c) => c.name),
                ...wbCls.badges.map((b) => b.label),
              ]
                .join(" ")
                .toLowerCase();
              return hay.includes(q);
            });
            if (
              visibleWbs.length === 0 &&
              (wbCategoryFilter !== "all" || (q && !activeCard?.name.toLowerCase().includes(q)))
            ) {
              return (
                <div className="rounded-[8px] border border-dashed border-[#D8C7A8] p-3 text-center text-[12.5px] text-[#8B7659]">
                  当前筛选条件下无匹配世界书
                </div>
              );
            }
            return visibleWbs.map((wb) => {
              const selected = selectedWbKey === wb.id;
              const mounted = Boolean(activeSession?.worldbookIds?.includes(wb.id));
              const isLinkedToActiveCard = worldbookMatchesCardLinks(wb, activeCard);
              const wbCls = classifyTheaterWorldbook(wb, globalRegexScripts, wbBindingCtx);
              return (
                <div
                  key={wb.id}
                  role="button"
                  tabIndex={0}
                  onClick={() => setSelectedWbKey(wb.id)}
                  onKeyDown={(e) => {
                    if (e.target !== e.currentTarget) return;
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      setSelectedWbKey(wb.id);
                    }
                  }}
                  className={`rounded-[8px] border px-2.5 py-2 transition-colors cursor-pointer ${
                    selected
                      ? "border-[#9C3B3B] bg-[#F4E3D7]/70"
                      : "border-[#E4D6BA] bg-[#FFFDF8] hover:border-[#C5AE86]"
                  }`}
                >
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      setSelectedWbKey(wb.id);
                    }}
                    className="w-full text-left cursor-pointer"
                  >
                    <div className="flex items-center justify-between gap-1.5">
                      <span className="truncate text-[13px] font-medium text-[#2C2116]">
                        {wb.name}
                      </span>
                      <span className="shrink-0 text-[12px] text-[#8A7557]">
                        {wb.entryCount ?? wb.entries.length} 条
                      </span>
                    </div>
                  </button>
                  {wbCls.badges.length > 0 && (
                    <div className="mt-1.5 flex flex-wrap items-center gap-1">
                      {wbCls.badges.map((badge, idx) => (
                        <span
                          key={`${wb.id}_b_${idx}`}
                          title={badge.title}
                          className={`rounded-full border px-2 py-0.5 text-[11.5px] ${assetBadgeToneClass(
                            badge.tone,
                          )}`}
                        >
                          {badge.label}
                        </span>
                      ))}
                    </div>
                  )}
                  <div className="mt-1.5 flex flex-wrap items-center justify-between gap-1.5 text-[12px]">
                    <div className="flex flex-wrap items-center gap-1">
                      {wb.enabledGlobally && (
                        <span
                          className={`rounded-full border px-2 py-0.5 text-[11.5px] font-medium ${assetBadgeToneClass(
                            "emerald",
                          )}`}
                        >
                          ★ 全局常驻
                        </span>
                      )}
                      {isLinkedToActiveCard && (
                        <span
                          title={`「${activeCard?.name}」卡内声明外挂，自动激活`}
                          className={`rounded-full border px-2 py-0.5 text-[11.5px] font-medium ${assetBadgeToneClass(
                            "crimson",
                          )}`}
                        >
                          🔗 随当前卡生效
                        </span>
                      )}
                      {wb.useSemantic && (
                        <span className="rounded bg-[#EEE4D1] px-2 py-0.5 text-[11.5px] text-[#665239]">
                          语义召回
                        </span>
                      )}
                    </div>
                    {activeSession && !wb.enabledGlobally && !isLinkedToActiveCard && (
                      <label
                        onClick={(e) => e.stopPropagation()}
                        className="inline-flex cursor-pointer items-center gap-1 text-[#7D2F2F]"
                      >
                        <input
                          type="checkbox"
                          className={checkCls}
                          checked={mounted}
                          onClick={(e) => e.stopPropagation()}
                          onChange={() => void handleToggleSessionWorldbook(wb.id)}
                        />
                        {mounted ? "📌 已挂载" : "本场挂载"}
                      </label>
                    )}
                  </div>
                </div>
              );
            });
          })()}

          {worldbooks.length === 0 && !activeCard && (
            <div className="rounded-[8px] border border-dashed border-[#D8C7A8] p-3 text-center text-[12.5px] text-[#8B7659]">
              尚未添加独立世界书，可点击上方新建或导入 SillyTavern JSON。
            </div>
          )}
        </div>
      </div>

      {/* Right worldbook + entries editor */}
      {wbDraft || isEditingCardLore ? (
        <div className={`${cardBg} flex min-h-0 flex-col overflow-hidden`}>
          {isSelectedWbHydrating && (
            <div className="flex items-center gap-2 border-b border-[#D8C194] bg-[#FBF4E4] px-4 py-2 text-[12.5px] text-[#7D5B2B]">
              <span className="inline-block h-2 w-2 animate-pulse rounded-full bg-[#8E3535]" />
              <span>
                {isCardLoreHydrating
                  ? "正在按需加载角色卡内嵌世界书，加载完成后即可编辑与保存……"
                  : "正在按需加载世界书完整词条内容，加载完成后即可编辑与保存……"}
              </span>
            </div>
          )}
          {/* Worldbook top config bar */}
          <fieldset
            disabled={isSelectedWbHydrating}
            className={`space-y-2 border-0 border-b border-[#E4D5B8] bg-[#F7EFE0]/70 m-0 p-3 ${
              isSelectedWbHydrating ? "opacity-65 pointer-events-none" : ""
            }`}
          >
            {wbDraft ? (
              <div className="space-y-2">
                <div className="flex flex-wrap items-center gap-2">
                  <input
                    className={`${inputCls} max-w-[240px] font-medium`}
                    value={wbDraft.name}
                    onChange={(e) => setWbDraft({ ...wbDraft, name: e.target.value })}
                    placeholder="世界书名称"
                  />
                  <label className="inline-flex cursor-pointer items-center gap-1.5 text-[12.5px] text-[#4C3B28]">
                    <input
                      type="checkbox"
                      className={checkCls}
                      checked={wbDraft.enabledGlobally}
                      onChange={(e) =>
                        setWbDraft({ ...wbDraft, enabledGlobally: e.target.checked })
                      }
                    />
                    全局常驻激活
                  </label>
                  <label
                    className="inline-flex cursor-pointer items-center gap-1.5 text-[12.5px] text-[#4C3B28]"
                    title="默认关闭（推荐关键词/正则确定性匹配）。开启后使用本地 E5 语义召回，Rust 引擎有效相似度下限为 0.80。"
                  >
                    <input
                      type="checkbox"
                      className={checkCls}
                      checked={wbDraft.useSemantic}
                      onChange={(e) => setWbDraft({ ...wbDraft, useSemantic: e.target.checked })}
                    />
                    启用本地 E5 语义召回（阈值 ≥ 0.80）
                  </label>
                  <div className="ml-auto flex items-center gap-1.5">
                    <button
                      type="button"
                      onClick={() => void handleExportWorldbook(wbDraft.id, wbDraft.name)}
                      className={btnInk}
                    >
                      导出 JSON
                    </button>
                    <button
                      type="button"
                      onClick={() => void handleDeleteWorldbook(wbDraft.id)}
                      disabled={busy}
                      className="rounded-[7px] border border-[#DFB5AE] bg-[#FAF0EE] px-2.5 py-1.5 text-[12.5px] text-[#9A3535] hover:bg-[#F5E0DC] cursor-pointer"
                    >
                      删除
                    </button>
                  </div>
                </div>

                {(() => {
                  const draftWbCls = classifyTheaterWorldbook(wbDraft, globalRegexScripts, {
                    cards,
                    cardWorldbookPrefs,
                    sessions,
                  });
                  const linkedTotal = draftWbCls.linkedGlobalRegexIds.length;
                  const linkedEnabled = draftWbCls.linkedGlobalRegexEnabledCount;
                  const boundCards = draftWbCls.cardBinding.boundCards;
                  return (
                    <>
                      {boundCards.length > 0 && (
                        <div className="flex flex-wrap items-center gap-1.5 rounded-[8px] border border-[#9E3B49]/28 bg-[#F8E9E4]/55 px-2.5 py-1.5 text-[12px]">
                          <span className="font-medium text-[#7D2B36]">
                            🔗 已绑定角色卡 ({boundCards.length})：
                          </span>
                          {boundCards.map((bc) => (
                            <span
                              key={`${bc.id}_${bc.source}`}
                              title={
                                bc.source === "declared"
                                  ? "由角色卡 PNG/CHARX 内声明自动外挂"
                                  : bc.source === "pref"
                                    ? "已记为该角色卡的常挂世界书（新开篇章自动挂载）"
                                    : "已在当前角色卡的篇章中挂载"
                              }
                              className={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[11.5px] ${
                                bc.source === "declared"
                                  ? assetBadgeToneClass("crimson")
                                  : bc.source === "pref"
                                    ? assetBadgeToneClass("indigo")
                                    : assetBadgeToneClass("amber")
                              }`}
                            >
                              <span>{bc.name}</span>
                              <span className="text-[11.5px] opacity-75">
                                {bc.source === "declared"
                                  ? "卡内声明"
                                  : bc.source === "pref"
                                    ? "卡绑记忆"
                                    : "篇章挂载"}
                              </span>
                            </span>
                          ))}
                        </div>
                      )}
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="text-[12.5px] font-medium text-[#6D5A42]">专用标记：</span>
                        <input
                          className={`${inputCls} !max-w-[210px] !py-1 text-[12.5px]`}
                          placeholder={
                            draftWbCls.effectiveScopeTag
                              ? `留空自动识别：${draftWbCls.effectiveScopeTag}`
                              : "如：专卡配套 / 模型专用补丁"
                          }
                          value={wbDraft.scopeTag ?? ""}
                          onChange={(e) => setWbDraft({ ...wbDraft, scopeTag: e.target.value })}
                        />
                        {WORLDBOOK_SCOPE_QUICK_OPTIONS.map((opt) => {
                          const active = (wbDraft.scopeTag ?? "").trim() === opt;
                          return (
                            <button
                              key={opt}
                              type="button"
                              onClick={() =>
                                setWbDraft({
                                  ...wbDraft,
                                  scopeTag: active ? "" : opt,
                                })
                              }
                              className={`rounded-full border px-2.5 py-0.5 text-[12px] transition-colors cursor-pointer ${
                                active
                                  ? "border-[#9E3B49]/55 bg-[#F8E9E4] font-medium text-[#862D3A]"
                                  : "border-[#DFCFAF] bg-[#FFFDF8] text-[#6E593F] hover:border-[#C5A265]"
                              }`}
                            >
                              {opt}
                            </button>
                          );
                        })}
                      </div>

                      {linkedTotal > 0 && (
                        <div className="flex flex-wrap items-center justify-between gap-2 rounded-[8px] border border-[#9E3B49]/35 bg-[#F8E9E4]/75 px-3 py-2 text-[12px] text-[#7D2B36]">
                          <span>
                            ✦ 检测到 GVU 系统包
                            {draftWbCls.gvuNamespace ? `（${draftWbCls.gvuNamespace}）` : ""}
                            ：已关联 <strong>{linkedTotal}</strong> 条全局正则，当前启用{" "}
                            <strong>
                              {linkedEnabled}/{linkedTotal}
                            </strong>{" "}
                            条
                            {linkedEnabled < linkedTotal
                              ? "（需启用配套正则才可解析变量标签）"
                              : ""}
                          </span>
                          <div className="flex items-center gap-1.5">
                            {linkedEnabled < linkedTotal ? (
                              <button
                                type="button"
                                disabled={busy}
                                onClick={() =>
                                  void handleToggleLinkedGvuRegexes(
                                    draftWbCls.linkedGlobalRegexIds,
                                    true,
                                  )
                                }
                                className="rounded border border-[#9E3B49]/50 bg-[#8E3535] px-2.5 py-0.5 text-[12px] font-medium text-[#FFFDF8] hover:bg-[#772A2A] cursor-pointer"
                              >
                                一键启用全部配套正则
                              </button>
                            ) : (
                              <button
                                type="button"
                                disabled={busy}
                                onClick={() =>
                                  void handleToggleLinkedGvuRegexes(
                                    draftWbCls.linkedGlobalRegexIds,
                                    false,
                                  )
                                }
                                className="rounded border border-[#C5A265]/55 bg-[#FFFDF8] px-2.5 py-0.5 text-[12px] text-[#6D563B] hover:bg-[#F5EBD7] cursor-pointer"
                              >
                                一键停用配套正则
                              </button>
                            )}
                            <button
                              type="button"
                              onClick={onOpenGlobalRegex}
                              className="rounded border border-[#C5A265]/45 bg-[#FFFDF8] px-2.5 py-0.5 text-[12px] text-[#6D563B] hover:bg-[#F5EBD7] cursor-pointer"
                            >
                              去正则页查看
                            </button>
                          </div>
                        </div>
                      )}
                    </>
                  );
                })()}
              </div>
            ) : (
              <div className="text-[13px] font-medium text-[#3A2C1D]">
                {activeCard?.name} · 卡片内嵌世界书（编辑后直接写回该角色卡）
              </div>
            )}

            {/* Collapsible Card Bio / Creator Notes Strip */}
            {bioStripTargetCard && (
              <div
                data-testid="worldbook-card-bio-strip"
                className={`rounded-[9px] border text-[12px] ${
                  isDarkCodex
                    ? "border-white/12 bg-white/[0.03] text-[#D8CFC2]"
                    : "border-[#DFCFAF] bg-[#FAF4E8]/85 text-[#4E3D2C]"
                }`}
              >
                <div className="flex flex-wrap items-center justify-between gap-2 px-3 py-1.5">
                  <button
                    type="button"
                    aria-expanded={bioStripExpanded}
                    data-testid="worldbook-card-bio-toggle"
                    onClick={handleToggleBioStrip}
                    className="inline-flex min-w-0 flex-1 items-center gap-1.5 text-left font-medium cursor-pointer"
                  >
                    <span className="shrink-0 text-[10px] opacity-75">
                      {bioStripExpanded ? "▾" : "▸"}
                    </span>
                    <span className="truncate">
                      角色卡简介 / 作者备注 · {bioStripTargetCard.name}
                    </span>
                  </button>
                  <button
                    type="button"
                    data-testid="worldbook-card-bio-open-modal"
                    onClick={() => setBioModalCard(bioStripTargetCard)}
                    className={`shrink-0 rounded-md border px-2 py-0.5 text-[11.5px] font-medium transition-colors cursor-pointer ${
                      isDarkCodex
                        ? "border-[#D8B986]/45 bg-[#D8B986]/12 text-[#EBD6AC] hover:bg-[#D8B986]/22"
                        : "border-[#CFB88E] bg-[#FFFDF8] text-[#6B4E2B] hover:bg-[#EFE4CE]"
                    }`}
                  >
                    弹窗查看全文
                  </button>
                </div>

                {bioStripExpanded && (
                  <div
                    className={`space-y-2 border-t px-3 py-2.5 ${
                      isDarkCodex ? "border-white/10" : "border-[#E5D5B6]"
                    }`}
                  >
                    {bioStripLoading ? (
                      <div className="text-[12px] opacity-75">正在按需读取完整角色卡简介与作者备注……</div>
                    ) : (
                      <>
                        {(bioStripTargetCard.tags?.length ?? 0) > 0 && (
                          <div className="flex flex-wrap gap-1">
                            {bioStripTargetCard.tags.slice(0, 10).map((tag) => {
                              const t = tag.trim();
                              if (!t) return null;
                              return (
                                <span
                                  key={t}
                                  className={`rounded-full border px-2 py-0 text-[10.5px] ${
                                    isDarkCodex
                                      ? "border-white/12 bg-white/[0.05] text-[#C8BBA4]"
                                      : "border-[#D9C5A0] bg-[#FFFDF8] text-[#6D563B]"
                                  }`}
                                >
                                  #{t}
                                </span>
                              );
                            })}
                          </div>
                        )}
                        {(() => {
                          const stripNotes = stripHiddenCbsComments(bioStripTargetCard.creatorNotes);
                          const stripDesc =
                            stripHiddenCbsComments(bioStripTargetCard.description) ||
                            stripHiddenCbsComments(bioStripTargetCard.summaryPreview);
                          const stripFirstMes = stripHiddenCbsComments(bioStripTargetCard.firstMes);
                          return (
                            <>
                              {stripNotes && (
                                <div className="space-y-0.5">
                                  <div
                                    className={`text-[11px] font-semibold ${
                                      isDarkCodex ? "text-[#E2C287]" : "text-[#7A5730]"
                                    }`}
                                  >
                                    作者备注摘要
                                  </div>
                                  <p className="line-clamp-4 whitespace-pre-wrap break-words text-[12px] leading-relaxed opacity-90">
                                    {stripNotes}
                                  </p>
                                </div>
                              )}
                              {stripDesc && (
                                <div className="space-y-0.5">
                                  <div
                                    className={`text-[11px] font-semibold ${
                                      isDarkCodex ? "text-[#E2C287]" : "text-[#7A5730]"
                                    }`}
                                  >
                                    角色设定摘要
                                  </div>
                                  <p className="line-clamp-3 whitespace-pre-wrap break-words text-[12px] leading-relaxed opacity-90">
                                    {stripDesc}
                                  </p>
                                </div>
                              )}
                              {!stripNotes && !stripDesc && stripFirstMes && (
                                <div className="space-y-0.5">
                                  <div
                                    className={`text-[11px] font-semibold ${
                                      isDarkCodex ? "text-[#E2C287]" : "text-[#7A5730]"
                                    }`}
                                  >
                                    开场白摘录
                                  </div>
                                  <p className="line-clamp-4 whitespace-pre-wrap break-words text-[12px] leading-relaxed opacity-90">
                                    {stripFirstMes}
                                  </p>
                                </div>
                              )}
                              {!stripNotes && !stripDesc && !stripFirstMes && (
                                <div className="text-[12px] opacity-70">
                                  该角色卡暂无作者备注、角色设定或开场白文本。
                                </div>
                              )}
                            </>
                          );
                        })()}
                      </>
                    )}
                  </div>
                )}
              </div>
            )}

            {/* Live Trigger Test Bar */}
            <div className="flex items-center gap-1.5">
              <input
                className={inputCls}
                placeholder="输入一句测试台词，实时检测哪些世界书词条会被触发……"
                value={wbTestInput}
                onChange={(e) => setWbTestInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") void handleTestWorldbook();
                }}
              />
              <button
                type="button"
                onClick={() => void handleTestWorldbook()}
                disabled={busy || !wbTestInput.trim()}
                className={`${btnInk} shrink-0`}
              >
                测试触发
              </button>
            </div>
            {wbTestHits && (
              <div className="flex flex-wrap items-center gap-1.5 text-[12px]">
                <span className="text-[#786348]">命中 {wbTestHits.length} 条：</span>
                {wbTestHits.length === 0 ? (
                  <span className="text-[#9A8568]">无词条触发</span>
                ) : (
                  wbTestHits.map((h) => (
                    <span
                      key={`${h.entryId}_${h.reason}`}
                      className="rounded border border-[#D4BD95] bg-[#FFFDF8] px-2 py-0.5 text-[#5A3428]"
                    >
                      {h.entryName} · {h.reason} · {POS_LABEL[h.position] ?? h.position}
                      {h.position === "at_depth"
                        ? `(${h.depth})`
                        : h.position === "outlet" && h.outletName?.trim()
                          ? `(${h.outletName.trim()})`
                          : ""}
                    </span>
                  ))
                )}
              </div>
            )}
          </fieldset>

          {/* Dual-pane entries list + entry editor */}
          <fieldset
            disabled={isSelectedWbHydrating}
            className={`grid min-h-0 flex-1 grid-cols-1 overflow-hidden border-0 m-0 p-0 lg:grid-cols-[236px_minmax(0,1fr)] ${
              isSelectedWbHydrating ? "opacity-65 pointer-events-none" : ""
            }`}
          >
            <div className="flex min-h-0 flex-col border-b border-[#E5D7BC] p-2.5 lg:border-b-0 lg:border-r">
              <button type="button" onClick={addLoreEntry} className={`${btnInk} mb-2 w-full`}>
                + 新增词条
              </button>
              {/* Compact Entry Search + Status Filter */}
              <div className="mb-2 space-y-1.5">
                <div className="relative">
                  <input
                    type="text"
                    className={`${inputCls} !py-1 !text-[12px] ${entrySearch ? "!pr-6" : ""}`}
                    placeholder="搜索词条名 / 关键词 / 正文…"
                    value={entrySearch}
                    onChange={(e) => setEntrySearch(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Escape" && entrySearch) {
                        e.preventDefault();
                        e.stopPropagation();
                        setEntrySearch("");
                      }
                    }}
                  />
                  {entrySearch && (
                    <button
                      type="button"
                      aria-label="清空词条搜索"
                      onClick={() => setEntrySearch("")}
                      className="absolute right-1.5 top-1/2 -translate-y-1/2 rounded px-1 text-[11px] text-[#8B7658] hover:text-[#2E2317] cursor-pointer"
                    >
                      ✕
                    </button>
                  )}
                </div>
                <div className="grid grid-cols-4 gap-1 text-[11px]">
                  {(
                    [
                      ["all", "全部"],
                      ["constant", "常驻"],
                      ["triggered", "触发"],
                      ["disabled", "停用"],
                    ] as const
                  ).map(([key, label]) => {
                    const active = entryStatusFilter === key;
                    return (
                      <button
                        key={key}
                        type="button"
                        onClick={() => setEntryStatusFilter(key)}
                        className={`rounded-[5px] border py-0.5 text-center transition-colors cursor-pointer ${
                          active
                            ? isDarkCodex
                              ? "border-amber-400/50 bg-amber-500/20 font-medium text-amber-100"
                              : "border-[#9C3B3B]/60 bg-[#F4E3D7] font-medium text-[#7F2A2A]"
                            : isDarkCodex
                              ? "border-slate-700/80 bg-[#1B1E26] text-slate-300 hover:text-white"
                              : "border-[#E4D6BA] bg-[#FFFDF8] text-[#6D5A42] hover:border-[#C5AE86]"
                        }`}
                      >
                        {label}
                      </button>
                    );
                  })}
                </div>
                {(entrySearch || entryStatusFilter !== "all") && (
                  <div className="flex items-center justify-between px-0.5 text-[11px] text-[#8B7658]">
                    <span>
                      显示 {filteredEntries.length}/{currentEntries.length} 条
                    </span>
                    <button
                      type="button"
                      onClick={() => {
                        setEntrySearch("");
                        setEntryStatusFilter("all");
                      }}
                      className="text-[#8E3535] hover:underline cursor-pointer"
                    >
                      重置
                    </button>
                  </div>
                )}
              </div>
              <div className="min-h-0 flex-1 space-y-1 overflow-y-auto pr-0.5">
                {filteredEntries.map((e) => {
                  const sel = e.id === selectedEntryId;
                  const entryReadOnly =
                    isSelectedWbHydrating ||
                    (isEditingCardLore && Boolean(effectiveActiveCard?.isSummary));
                  const firstLine =
                    e.content
                      .split(/\r?\n/)
                      .map((l) => l.trim())
                      .find(Boolean) ?? "";
                  const displayTitle =
                    e.name && !/^lore_\d+$/.test(e.name.trim())
                      ? e.name
                      : e.keys[0] || firstLine || e.id;
                  const subline =
                    e.keys.length > 0
                      ? e.keys.join(", ")
                      : firstLine && firstLine !== displayTitle
                        ? firstLine
                        : `${e.content.length} 字`;
                  return (
                    <div
                      key={e.id}
                      className={`flex w-full items-start gap-1.5 rounded-[7px] border px-2.5 py-2 text-left text-[12.5px] transition-colors ${
                        sel
                          ? "border-[#9C3B3B] bg-[#F4E3D7]/70"
                          : "border-[#E8DAC0] bg-[#FFFDF8] hover:border-[#C5AE86]"
                      } ${e.enabled === false ? "opacity-55" : ""}`}
                    >
                      <input
                        type="checkbox"
                        className={`${checkCls} mt-0.5 shrink-0`}
                        checked={e.enabled !== false}
                        disabled={entryReadOnly}
                        aria-label={`启用或停用词条 ${displayTitle}`}
                        onChange={(ev) =>
                          updateEntryById(e.id, { enabled: ev.target.checked })
                        }
                      />
                      <button
                        type="button"
                        onClick={() => setSelectedEntryId(e.id)}
                        className="min-w-0 flex-1 bg-transparent text-left cursor-pointer"
                      >
                        <div className="flex items-center justify-between gap-1.5">
                          <span className="truncate font-medium text-[#2E2317]">
                            {displayTitle}
                          </span>
                          {e.constant && (
                            <span className="shrink-0 rounded bg-[#E6ECF6] px-1.5 py-0.5 text-[11.5px] text-[#334A78]">
                              常驻
                            </span>
                          )}
                        </div>
                        <div className="mt-0.5 truncate text-[12px] text-[#8B7658]">
                          {subline}
                        </div>
                      </button>
                    </div>
                  );
                })}
                {currentEntries.length === 0 && (
                  <div className="p-3 text-center text-[12.5px] text-[#8E795C]">
                    暂无词条，点击上方新增。
                  </div>
                )}
                {currentEntries.length > 0 && filteredEntries.length === 0 && (
                  <div className="p-3 text-center text-[12px] text-[#8E795C]">
                    当前筛选条件下无匹配词条。
                  </div>
                )}
              </div>
            </div>

            {/* Selected Entry Editor — flex-1 fills full vertical height */}
            <div className="flex min-h-0 flex-col overflow-hidden p-3">
              {activeEntry ? (
                <div className="flex min-h-0 flex-1 flex-col gap-2.5">
                  <div className="flex shrink-0 flex-wrap items-center justify-between gap-2">
                    <input
                      className={`${inputCls} max-w-[260px] font-medium`}
                      value={activeEntry.name ?? ""}
                      placeholder="词条标题 / 备注"
                      onChange={(e) => updateActiveEntry({ name: e.target.value })}
                    />
                    <div className="flex flex-wrap items-center gap-2.5 text-[12.5px] text-[#513F2B]">
                      <label className="inline-flex cursor-pointer items-center gap-1">
                        <input
                          type="checkbox"
                          className={checkCls}
                          checked={activeEntry.enabled !== false}
                          onChange={(e) => updateActiveEntry({ enabled: e.target.checked })}
                        />
                        启用
                      </label>
                      <label className="inline-flex cursor-pointer items-center gap-1">
                        <input
                          type="checkbox"
                          className={checkCls}
                          checked={Boolean(activeEntry.constant)}
                          onChange={(e) => updateActiveEntry({ constant: e.target.checked })}
                        />
                        常驻蓝灯
                      </label>
                      <label className="inline-flex cursor-pointer items-center gap-1">
                        <input
                          type="checkbox"
                          className={checkCls}
                          checked={Boolean(activeEntry.selective)}
                          onChange={(e) => updateActiveEntry({ selective: e.target.checked })}
                        />
                        次级词过滤
                      </label>
                      <label className="inline-flex cursor-pointer items-center gap-1">
                        <input
                          type="checkbox"
                          className={checkCls}
                          checked={Boolean(activeEntry.useRegex)}
                          onChange={(e) => updateActiveEntry({ useRegex: e.target.checked })}
                        />
                        正则键
                      </label>
                      <label className="inline-flex cursor-pointer items-center gap-1">
                        <input
                          type="checkbox"
                          className={checkCls}
                          checked={Boolean(activeEntry.preventRecursion)}
                          onChange={(e) =>
                            updateActiveEntry({ preventRecursion: e.target.checked })
                          }
                        />
                        禁止递归
                      </label>
                      <button
                        type="button"
                        onClick={() => deleteLoreEntry(activeEntry.id)}
                        className="text-[12.5px] text-[#9A3535] hover:underline cursor-pointer"
                      >
                        删除词条
                      </button>
                    </div>
                  </div>

                  <div className="grid shrink-0 grid-cols-1 gap-2 sm:grid-cols-2">
                    <div>
                      <label className="text-[12.5px] font-medium text-[#7A664C]">
                        主触发关键词（逗号分隔，支持 /regex/i）
                      </label>
                      <input
                        className={inputCls}
                        value={(activeEntry.keys ?? []).join(", ")}
                        onChange={(e) =>
                          updateActiveEntry({
                            keys: e.target.value
                              .split(/[,，]/)
                              .map((s) => s.trim())
                              .filter(Boolean),
                          })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#7A664C]">
                        次级关键词（勾选「次级词过滤」时需同时命中）
                      </label>
                      <input
                        className={inputCls}
                        value={(activeEntry.secondaryKeys ?? []).join(", ")}
                        onChange={(e) =>
                          updateActiveEntry({
                            secondaryKeys: e.target.value
                              .split(/[,，]/)
                              .map((s) => s.trim())
                              .filter(Boolean),
                          })
                        }
                      />
                    </div>
                  </div>

                  <div className="grid shrink-0 grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-6">
                    <div>
                      <label className="text-[12.5px] font-medium text-[#7A664C]">注入位置</label>
                      <Select
                        tone={selectTone}
                        size="sm"
                        aria-label="词条注入位置"
                        value={activeEntry.position ?? "after_char"}
                        onChange={(val) =>
                          updateActiveEntry({
                            position: val as TheaterLorebookPosition,
                          })
                        }
                        options={THEATER_LOREBOOK_POSITION_OPTIONS}
                      />
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#7A664C]">深度 @D</label>
                      <input
                        type="number"
                        min="0"
                        max="32"
                        className={inputCls}
                        disabled={(activeEntry.position ?? "after_char") !== "at_depth"}
                        value={activeEntry.depth ?? 4}
                        onChange={(e) =>
                          updateActiveEntry({ depth: Math.max(0, Number(e.target.value) || 0) })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#7A664C]">
                        插入顺序 Order
                      </label>
                      <input
                        type="number"
                        className={inputCls}
                        value={activeEntry.order ?? 100}
                        onChange={(e) =>
                          updateActiveEntry({ order: Number(e.target.value) || 100 })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#7A664C]">预算优先级</label>
                      <input
                        type="number"
                        className={inputCls}
                        value={activeEntry.priority ?? 10}
                        onChange={(e) =>
                          updateActiveEntry({ priority: Number(e.target.value) || 10 })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#7A664C]">扫描轮深</label>
                      <input
                        type="number"
                        min="0"
                        placeholder="默认"
                        className={inputCls}
                        value={activeEntry.scanDepth ?? ""}
                        onChange={(e) =>
                          updateActiveEntry({
                            scanDepth: e.target.value === "" ? null : Number(e.target.value),
                          })
                        }
                      />
                    </div>
                    <div>
                      <label className="text-[12.5px] font-medium text-[#7A664C]">递归延迟</label>
                      <input
                        type="number"
                        min={0}
                        max={10}
                        aria-label="递归延迟层级"
                        placeholder="0 (不延迟)"
                        className={inputCls}
                        value={activeEntry.delayUntilRecursion ?? ""}
                        onChange={(e) => {
                          const raw = e.target.value.trim();
                          if (!raw) {
                            updateActiveEntry({ delayUntilRecursion: null });
                            return;
                          }
                          const n = Math.min(10, Math.max(0, Math.floor(Number(raw) || 0)));
                          updateActiveEntry({ delayUntilRecursion: n > 0 ? n : null });
                        }}
                      />
                    </div>
                  </div>

                  {(activeEntry.position ?? "after_char") === "outlet" && (
                    <div className="shrink-0">
                      <label className="text-[12.5px] font-medium text-[#7A664C]">
                        Outlet 名称（供模板 {"{{outlet::名称}}"} 占位引用）
                      </label>
                      <input
                        aria-label="Outlet 出口名称"
                        className={inputCls}
                        placeholder="如：status_slot"
                        value={activeEntry.outletName ?? ""}
                        onChange={(e) => {
                          const val = e.target.value;
                          updateActiveEntry({
                            outletName: val.trim() ? val : undefined,
                          });
                        }}
                      />
                    </div>
                  )}

                  <div className="flex min-h-0 flex-1 flex-col">
                    <div className="mb-1 flex items-center justify-between gap-2 text-[12px] text-[#7A664C]">
                      <label className="font-medium">
                        词条正文（支持 {"{{char}}"} / {"{{user}}"} / {"{{getvar::k}}"}）
                      </label>
                      <div className="flex items-center gap-2 shrink-0">
                        <span>{activeEntry.content.length} 字</span>
                        <button
                          type="button"
                          onClick={() => setProseMonoMode((v) => !v)}
                          title={
                            proseMonoMode
                              ? "切换为正文无衬线字体"
                              : "切换为等宽字体（适合查看 EJS/模板语法）"
                          }
                          className={`rounded border px-2 py-0.5 text-[12px] transition-colors cursor-pointer ${
                            proseMonoMode
                              ? isDarkCodex
                                ? "border-[#D8B986]/55 bg-[#D8B986]/16 text-[#F3DFB8]"
                                : "border-[#8E3535]/55 bg-[#F5E1DC] text-[#7D2828]"
                              : isDarkCodex
                                ? "border-white/15 bg-white/5 text-[#9CA3AF] hover:text-[#E5E7EB]"
                                : "border-[#D6C3A0] bg-[#FAF4E8] text-[#6E5C45] hover:text-[#3A2C1D]"
                          }`}
                        >
                          {proseMonoMode ? "等宽" : "正文"}
                        </button>
                      </div>
                    </div>
                    <textarea
                      ref={wbTextareaRef}
                      className={`${proseTextareaCls} min-h-[180px] flex-1 resize-none`}
                      value={activeEntry.content}
                      onScroll={(e) => {
                        if (activeWbEntryScrollKey) {
                          wbScrollMapRef.current.set(
                            activeWbEntryScrollKey,
                            e.currentTarget.scrollTop,
                          );
                        }
                      }}
                      onChange={(e) => updateActiveEntry({ content: e.target.value })}
                      placeholder="输入该世界书词条注入给模型的设定内容……"
                    />
                  </div>
                </div>
              ) : (
                <div className="flex h-full items-center justify-center text-[12.5px] text-[#8B7659]">
                  {isSelectedWbHydrating
                    ? "正在加载完整词条列表……"
                    : "在左侧选择或新增一条词条进行编辑"}
                </div>
              )}
            </div>
          </fieldset>

          <div className="flex items-center justify-end gap-2 border-t border-[#DECBA8] bg-[#F4E9D6]/85 px-4 py-2.5">
            {wbDirty && (
              <span className="rounded-full border border-[#C67B5C]/55 bg-[#FBF0EA] px-2 py-0.5 text-[12px] font-medium text-[#8C3726]">
                未保存
              </span>
            )}
            <GrimoireButton
              variant="seal"
              size="md"
              onClick={() => void handleSaveWorldbook()}
              disabled={busy || isSelectedWbHydrating}
            >
              {isSelectedWbHydrating
                ? "正在加载典籍词条…"
                : wbDirty
                  ? "保存典籍修改 *"
                  : "保存典籍修改"}
            </GrimoireButton>
          </div>
        </div>
      ) : (
        <div className={`${cardBg} flex items-center justify-center p-6 text-[13px] text-[#7D6A50]`}>
          请新建或导入一本世界书
        </div>
      )}

      <TheaterCardBioModal
        card={bioModalCard}
        avatarSrc={
          bioModalCard
            ? (() => {
                const p = resolveCardExpressionSprite(bioModalCard, "gentle");
                return p ? convertFileSrc(p) : null;
              })()
            : null
        }
        isDark={isDarkCodex}
        onClose={() => setBioModalCard(null)}
        onNotice={setNotice}
      />
    </div>
  );
}
