import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  WORLD_LAWS_MAX_PER_CARD,
  formatTheaterLedgerAmount,
  formatTheaterLedgerQuantity,
  theaterApi,
  type TheaterBudgetTier,
  type TheaterCardWorldLawsCache,
  type TheaterLedgerObligation,
  type TheaterLedgerObligationKind,
  type TheaterLedgerObligationStatus,
  type TheaterLedgerOp,
  type TheaterResourceLedgerSummary,
  type TheaterSession,
  type TheaterWorldLawItem,
  type WorldLawsDistillationPreview,
} from "../../../Service/theaterApi";
import { GrimoireButton, GrimoireCheckbox } from "../../Grimoire/GrimoireControls";
import { Select } from "../../ui/select";
import { theaterSessionStore, useTheaterSessionStore } from "../stores/theaterSessionStore";
import { theaterFoley } from "../theaterFoley";
import {
  CheckIcon,
  ChevronDownIcon,
  ChevronRightIcon,
  PlusIcon,
  RefreshCwIcon,
  ScrollTextIcon,
  SparklesIcon,
  Trash2Icon,
} from "../TheaterIcons";

function formatCompactTokCount(tokens: number): string {
  if (!Number.isFinite(tokens) || tokens <= 0) return "0";
  if (tokens >= 1000) {
    return `${(tokens / 1000).toFixed(1)}K`;
  }
  return String(Math.round(tokens));
}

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

export interface WorldLawsAndObligationsSectionProps {
  activeSession: TheaterSession;
  activeCardId: string;
  activeBudgetTier: TheaterBudgetTier;
  directorMode?: boolean;
  onShowNotice: (msg: string) => void;
}

export const WorldLawsAndObligationsSection: React.FC<WorldLawsAndObligationsSectionProps> = ({
  activeSession,
  activeCardId,
  activeBudgetTier,
  directorMode = false,
  onShowNotice,
}) => {
  const theaterSnapshot = useTheaterSessionStore((s) => s.theaterSnapshot);
  const activeSessionId = activeSession.id;
  const activeLeafId = activeSession.activeLeafId ?? "";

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

  // Lean Phase 5B: Deterministic Obligation / Contract tracker
  const [ledgerSummary, setLedgerSummary] = useState<TheaterResourceLedgerSummary | null>(
    activeSession.resourceLedgerSummary ?? null,
  );
  const [ledgerLoading, setLedgerLoading] = useState(false);
  const [ledgerBusyId, setLedgerBusyId] = useState<string | null>(null);
  const [ledgerError, setLedgerError] = useState<string | null>(null);
  const [closedObligationsExpanded, setClosedObligationsExpanded] = useState(false);
  const [obligationsSectionExpanded, setObligationsSectionExpanded] = useState<boolean>(() => {
    const initial = activeSession.resourceLedgerSummary;
    return Boolean(
      (initial?.openObligations?.length ?? 0) > 0 ||
        (initial?.closedObligations?.length ?? 0) > 0 ||
        (initial?.resources?.length ?? 0) > 0,
    );
  });
  const [newAccountOpen, setNewAccountOpen] = useState(false);
  const [newAccLabel, setNewAccLabel] = useState("");
  const [newAccBalance, setNewAccBalance] = useState("");
  const [newAccUnit, setNewAccUnit] = useState("G");
  const [newObligationOpen, setNewObligationOpen] = useState(false);
  const [newObTitle, setNewObTitle] = useState("");
  const [newObKind, setNewObKind] = useState<TheaterLedgerObligationKind>("debt");
  const [newObCreditor, setNewObCreditor] = useState("");
  const [newObDebtor, setNewObDebtor] = useState("");
  const [newObUnit, setNewObUnit] = useState("G");
  const [newObAmount, setNewObAmount] = useState("");
  const [newObDueHint, setNewObDueHint] = useState("");
  const [newObRuleIds, setNewObRuleIds] = useState<string[]>([]);
  const [newObAgendaTags, setNewObAgendaTags] = useState<string[]>([]);
  const [newObAgendaTagsCustom, setNewObAgendaTagsCustom] = useState("");
  const [directorAgendaOptions, setDirectorAgendaOptions] = useState<
    Array<{ tag: string; label: string }>
  >([]);
  const [activeLedgerAction, setActiveLedgerAction] = useState<{
    obligationId: string;
    mode: "settle" | "extend";
  } | null>(null);
  const [settleAmountInput, setSettleAmountInput] = useState("");
  const [settleResourceId, setSettleResourceId] = useState("");
  const [extendDueInput, setExtendDueInput] = useState("");
  const ledgerFetchSeqRef = useRef(0);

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

  useEffect(() => {
    setNewAccountOpen(false);
    setNewObligationOpen(false);
    setNewObRuleIds([]);
    setNewObAgendaTags([]);
    setNewObAgendaTagsCustom("");
    setDirectorAgendaOptions([]);
    setActiveLedgerAction(null);
    setLedgerError(null);
    setClosedObligationsExpanded(false);
    const initial = activeSession.resourceLedgerSummary;
    setObligationsSectionExpanded(
      Boolean(
        (initial?.openObligations?.length ?? 0) > 0 ||
          (initial?.closedObligations?.length ?? 0) > 0 ||
          (initial?.resources?.length ?? 0) > 0,
      ),
    );
  }, [activeSessionId]);

  // Spoiler-safe: only fetch active offstage agendas when Director Mode + new obligation form are open.
  useEffect(() => {
    if (!directorMode || !newObligationOpen || !activeSessionId) {
      if (!directorMode) setDirectorAgendaOptions([]);
      return;
    }
    let cancelled = false;
    void theaterApi
      .getMindHistory({
        sessionId: activeSessionId,
        leafId: activeLeafId || undefined,
        directorMode: true,
        limit: 1,
      })
      .then(async (page) => {
        if (cancelled) return;
        const collected: Array<{ tag: string; label: string }> = [];
        const seen = new Set<string>();
        const pushAgendas = (
          actorName: string,
          agendas?: Array<{ id: string; intent: string; status: string }>,
        ) => {
          for (const ag of agendas ?? []) {
            if (ag.status === "outcome" || ag.status === "cancelled") continue;
            const tag = (ag.id || ag.intent).trim();
            const display = (ag.intent || ag.id).trim();
            if (!tag || seen.has(tag)) continue;
            seen.add(tag);
            collected.push({ tag, label: actorName ? `${actorName} · ${display}` : display });
          }
        };
        if (page.actorView) {
          pushAgendas(page.actorView.actor.canonicalName, page.actorView.agendas);
        }
        const otherActors = (page.actors ?? [])
          .filter((a) => a.activeAgendaCount > 0 && a.actorId !== page.selectedActorId)
          .slice(0, 6);
        for (const actor of otherActors) {
          try {
            const sub = await theaterApi.getMindHistory({
              sessionId: activeSessionId,
              leafId: activeLeafId || undefined,
              actorId: actor.actorId,
              directorMode: true,
              limit: 1,
            });
            if (cancelled) return;
            if (sub.actorView) {
              pushAgendas(sub.actorView.actor.canonicalName, sub.actorView.agendas);
            }
          } catch {
            // ignore individual actor fetch error
          }
        }
        if (!cancelled) setDirectorAgendaOptions(collected);
      })
      .catch(() => {
        if (!cancelled) setDirectorAgendaOptions([]);
      });
    return () => {
      cancelled = true;
    };
  }, [directorMode, newObligationOpen, activeSessionId, activeLeafId]);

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
  const hasLedgerItems =
    openObligations.length > 0 || closedObligations.length > 0 || ledgerResources.length > 0;

  useEffect(() => {
    if (hasLedgerItems || newAccountOpen || newObligationOpen || Boolean(ledgerError)) {
      setObligationsSectionExpanded(true);
    }
  }, [hasLedgerItems, newAccountOpen, newObligationOpen, ledgerError]);

  const linkableRuleOptions = useMemo(() => {
    const out: Array<{ id: string; title: string; source: "world_law" | "curated" }> = [];
    const seen = new Set<string>();
    for (const law of worldLaws) {
      if (!law.id || seen.has(law.id)) continue;
      seen.add(law.id);
      out.push({ id: law.id, title: law.title || law.id, source: "world_law" });
    }
    const curated = activeCardId
      ? theaterSnapshot?.cardWorldInferenceRules?.[activeCardId] ?? []
      : [];
    for (const rule of curated) {
      if (!rule.id || seen.has(rule.id)) continue;
      seen.add(rule.id);
      out.push({ id: rule.id, title: rule.title || rule.id, source: "curated" });
    }
    return out;
  }, [worldLaws, theaterSnapshot?.cardWorldInferenceRules, activeCardId]);

  const ruleTitleById = useMemo(() => {
    const map = new Map<string, string>();
    for (const r of linkableRuleOptions) {
      map.set(r.id, r.title);
    }
    return map;
  }, [linkableRuleOptions]);

  const linkableAgendaTagOptions = useMemo(() => {
    const out: Array<{ tag: string; label: string }> = [];
    const seen = new Set<string>();
    for (const item of directorAgendaOptions) {
      if (!item.tag || seen.has(item.tag)) continue;
      seen.add(item.tag);
      out.push(item);
    }
    for (const ob of [...openObligations, ...closedObligations]) {
      for (const tag of ob.extinguishesAgendaTags ?? []) {
        const t = tag.trim();
        if (!t || seen.has(t)) continue;
        seen.add(t);
        out.push({ tag: t, label: t });
      }
    }
    return out;
  }, [directorAgendaOptions, openObligations, closedObligations]);

  const handleCreateResourceAccount = async () => {
    const label = newAccLabel.trim();
    const unit = newAccUnit.trim() || "G";
    if (!label) {
      setLedgerError("请填写资源账户名称。");
      return;
    }
    let scale = 0;
    let balance: { kind: "unknown" } | { kind: "known"; amount: number; scale?: number } = {
      kind: "unknown",
    };
    if (newAccBalance.trim()) {
      const parsed = parseDecimalToScaledInt(newAccBalance);
      if (!parsed) {
        setLedgerError("初始余额请填写非负数字，或留空记为「未知」。");
        return;
      }
      scale = parsed.scale;
      balance = { kind: "known", amount: parsed.amount, scale };
    }
    theaterFoley.playClick("brass");
    setLedgerBusyId("__create_account__");
    setLedgerError(null);
    try {
      const res = await theaterApi.upsertResourceAccount({
        sessionId: activeSessionId,
        label,
        unit,
        scale,
        balance,
        shortageThreshold: null,
      });
      if (res.summary) {
        setLedgerSummary(res.summary);
      }
      const handlers = theaterSessionStore.getHandlers();
      if (res.session) {
        handlers.onSessionUpdated(res.session);
      } else if (res.summary) {
        handlers.setActiveSession((prev) =>
          prev && prev.id === activeSessionId
            ? { ...prev, resourceLedgerSummary: res.summary }
            : prev,
        );
      }
      onShowNotice(`已创建资源账户「${label}」，现可在核销契约时同步扣款`);
      setNewAccountOpen(false);
      setNewAccLabel("");
      setNewAccBalance("");
    } catch (err) {
      const msg = String(err);
      setLedgerError(msg);
      onShowNotice(`创建资源账户失败：${msg}`);
    } finally {
      setLedgerBusyId(null);
    }
  };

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
    const customAgendaTags = newObAgendaTagsCustom
      .split(/[,，\n]/)
      .map((s) => s.trim())
      .filter(Boolean);
    const mergedAgendaTags = Array.from(new Set([...newObAgendaTags, ...customAgendaTags]));
    const mergedRuleIds = Array.from(new Set(newObRuleIds));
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
        extinguishesRuleIds: mergedRuleIds,
        extinguishesAgendaTags: mergedAgendaTags,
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
      setNewObRuleIds([]);
      setNewObAgendaTags([]);
      setNewObAgendaTagsCustom("");
    }
  };

  const isObligationsOpen = obligationsSectionExpanded || hasLedgerItems;

  return (
    <>
      {/* ==================================================================== */}
      {/* PHASE 5A + 5B: WORLD LAWS CACHE & DETERMINISTIC OBLIGATIONS TRACKER */}
      {/* ==================================================================== */}
      <section aria-label="世界规律与契约核销" className="space-y-3.5">
        {/* Phase 5A: Universal Per-Card World Laws */}
        <div
          data-testid="card-world-laws-section"
          className="rounded-xl border border-[var(--th-border)] bg-[var(--th-bg-elevated)] p-4 space-y-3"
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <button
              type="button"
              aria-expanded={worldLawsExpanded}
              title="按当前角色卡缓存常驻规则，后续回合零额外模型开销"
              onClick={() => {
                theaterFoley.playClick("soft");
                setWorldLawsExpanded((v) => !v);
              }}
              className="flex min-w-0 flex-1 items-center gap-2 text-left cursor-pointer"
            >
              <SparklesIcon className="h-4 w-4 shrink-0 text-[var(--th-accent)]" />
              <span className="truncate font-semibold text-[13.5px] text-[var(--th-ink-primary)]">
                世界基本规律
              </span>
              <span className="shrink-0 rounded-full border border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-2 py-0.5 text-[12px] font-medium text-[var(--th-ink-secondary)]">
                {worldLawsLoading
                  ? "读取中"
                  : worldLaws.length > 0
                    ? `${enabledWorldLawsCount}/${worldLaws.length} 条`
                    : "0 条"}
              </span>
              {worldLawsStale && (
                <span className="shrink-0 rounded-full border border-[var(--th-accent)] bg-[var(--th-accent-soft)] px-2 py-0.5 text-[12px] font-medium text-[var(--th-accent)]">
                  建议刷新
                </span>
              )}
              {worldLawsExpanded ? (
                <ChevronDownIcon className="h-3.5 w-3.5 shrink-0 text-[var(--th-ink-muted)]" />
              ) : (
                <ChevronRightIcon className="h-3.5 w-3.5 shrink-0 text-[var(--th-ink-muted)]" />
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
                <span className="inline-flex items-center gap-1.5">
                  <RefreshCwIcon
                    className={`h-3.5 w-3.5 shrink-0 ${worldLawsDistilling ? "animate-spin" : ""}`}
                  />
                  <span>
                    {worldLawsDistilling
                      ? "提炼中…"
                      : worldLaws.length === 0
                        ? "AI 提炼规律"
                        : "重新提炼"}
                  </span>
                </span>
              </GrimoireButton>
            </div>
          </div>

          {worldLawsError && (
            <div
              data-testid="card-world-laws-error"
              className="rounded-lg border border-[var(--th-danger)] bg-[var(--th-danger-soft)] px-3 py-2 text-[12.5px] leading-[1.55] text-[var(--th-danger)]"
            >
              {worldLawsError}
            </div>
          )}

          {worldLawsPreview && (
            <div
              data-testid="card-world-laws-preview"
              title={`预计提炼输入 ~${worldLawsPreview.estimatedInputTokens.toLocaleString()} / ${Math.round(worldLawsPreview.budgetTokens / 1024)}K tok（提炼 1 次后按卡缓存，后续 0 额外调用）`}
              className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-3 py-2 text-[12px] leading-[1.5] text-[var(--th-ink-secondary)]"
            >
              <span>
                世界书覆盖{" "}
                <strong className="font-mono font-semibold text-[var(--th-ink-primary)]">
                  {worldLawsPreview.includedEntryCount}/{worldLawsPreview.eligibleEntryCount}
                </strong>{" "}
                条
                {worldLawsPreview.truncatedEntryCount > 0
                  ? `（含精简 ${worldLawsPreview.truncatedEntryCount} 条）`
                  : ""}
                {" · "}目标 {worldLawsPreview.targetLawsMin}–{worldLawsPreview.targetLawsMax} 条
              </span>
              <span className="font-mono text-[var(--th-ink-muted)]">
                预计 ~{formatCompactTokCount(worldLawsPreview.estimatedInputTokens)} tok · 缓存复用
              </span>
            </div>
          )}

          {worldLawsExpanded && (
            <div className="space-y-2.5 border-t border-[var(--th-border)] pt-3">
              {worldLaws.length === 0 ? (
                <p className="text-[12px] leading-[1.65] text-[var(--th-ink-muted)]">
                  一次性从当前角色卡与世界书中提炼常驻世界规则并按卡缓存，后续回合自动按场景生效，不额外消耗模型调用。
                </p>
              ) : (
                <div className="space-y-2.5">
                  {worldLaws.map((law) => (
                    <div
                      key={law.id}
                      data-testid="card-world-law-item"
                      className={`rounded-lg border border-[var(--th-border)] bg-[var(--th-bg-surface)] p-3 space-y-2 transition-opacity ${
                        law.enabled ? "" : "opacity-60"
                      }`}
                    >
                      <div className="flex items-start justify-between gap-2.5">
                        <label className="flex min-w-0 flex-1 items-start gap-2.5 cursor-pointer">
                          <GrimoireCheckbox
                            checked={law.enabled}
                            disabled={worldLawsSaving || worldLawsDistilling}
                            ariaLabel={`启用世界规律 ${law.title}`}
                            onChange={(checked) => handleToggleWorldLawEnabled(law, checked)}
                          />
                          <div className="min-w-0 flex-1 space-y-1.5">
                            <div className="flex flex-wrap items-center gap-1.5">
                              <span className="font-semibold text-[13px] text-[var(--th-ink-primary)]">
                                {law.title}
                              </span>
                              {law.audience === "restricted" && (
                                <span className="rounded-full bg-[var(--th-danger-soft)] px-2 py-0.5 text-[11.5px] font-medium text-[var(--th-danger)]">
                                  受限
                                </span>
                              )}
                              {law.userEdited && (
                                <span className="rounded-full bg-[var(--th-accent-soft)] px-2 py-0.5 text-[11.5px] font-medium text-[var(--th-accent)]">
                                  已微调
                                </span>
                              )}
                            </div>
                            <p className="text-[12.5px] leading-[1.6] text-[var(--th-ink-secondary)] break-words">
                              <span>{law.premise}</span>
                              <span className="mx-1.5 font-mono text-[var(--th-ink-muted)]">→</span>
                              <span className="font-medium text-[var(--th-ink-primary)]">
                                {law.consequencePattern}
                              </span>
                            </p>
                            {law.triggerKeywords.length > 0 && (
                              <div className="flex flex-wrap gap-1.5 pt-0.5">
                                {law.triggerKeywords.map((kw, idx) => (
                                  <span
                                    key={`${law.id}-kw-${idx}`}
                                    className="rounded-md border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-2 py-0.5 text-[11.5px] text-[var(--th-ink-secondary)]"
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
                          className="shrink-0 inline-flex h-7 w-7 items-center justify-center rounded-md border border-transparent text-[var(--th-ink-muted)] transition-colors hover:border-[var(--th-danger)] hover:bg-[var(--th-danger-soft)] hover:text-[var(--th-danger)] disabled:opacity-45 cursor-pointer"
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

        {/* Lean Phase 5B: Progressive-Disclosure Obligations & Resource Accounts */}
        <div
          data-testid="resource-ledger-obligations-section"
          className="rounded-xl border border-[var(--th-border)] bg-[var(--th-bg-elevated)] transition-colors"
        >
          {!isObligationsOpen ? (
            <div className="flex flex-wrap items-center justify-between gap-2 px-4 py-3">
              <button
                type="button"
                aria-expanded={false}
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setObligationsSectionExpanded(true);
                }}
                className="flex min-w-0 flex-1 items-center gap-2 text-left cursor-pointer"
              >
                <ScrollTextIcon className="h-4 w-4 shrink-0 text-[var(--th-ink-muted)]" />
                <span className="truncate font-semibold text-[13px] text-[var(--th-ink-primary)]">
                  契约与账本
                </span>
                <span className="shrink-0 rounded-full border border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-2 py-0.5 text-[12px] text-[var(--th-ink-muted)]">
                  {ledgerLoading ? "读取中" : "暂无未决"}
                </span>
              </button>

              <div className="flex shrink-0 items-center gap-1.5">
                <button
                  type="button"
                  data-testid="toggle-new-obligation-form-btn"
                  disabled={ledgerBusyId !== null}
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    setLedgerError(null);
                    setObligationsSectionExpanded(true);
                    setNewObligationOpen(true);
                  }}
                  className="inline-flex items-center gap-1 rounded-md border border-[var(--th-border)] bg-[var(--th-bg-surface)] px-2.5 py-1 text-[12px] font-medium text-[var(--th-ink-secondary)] transition-colors hover:border-[var(--th-border-strong)] hover:text-[var(--th-ink-primary)] disabled:opacity-45 cursor-pointer"
                >
                  <PlusIcon className="h-3.5 w-3.5" />
                  <span>记录</span>
                </button>
                <button
                  type="button"
                  aria-expanded={false}
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    setObligationsSectionExpanded(true);
                  }}
                  className="inline-flex items-center gap-1 rounded-md px-2 py-1 text-[12px] font-medium text-[var(--th-ink-muted)] transition-colors hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-ink-primary)] cursor-pointer"
                >
                  <span>展开</span>
                  <ChevronDownIcon className="h-3.5 w-3.5" />
                </button>
              </div>
            </div>
          ) : (
            <div className="p-4 space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2 min-w-0">
                  <ScrollTextIcon className="h-4 w-4 shrink-0 text-[var(--th-accent)]" />
                  <span className="font-semibold text-[13.5px] text-[var(--th-ink-primary)]">
                    契约与账本
                  </span>
                  <span className="rounded-full border border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-2 py-0.5 text-[12px] font-medium text-[var(--th-ink-secondary)]">
                    {ledgerLoading ? "读取中" : `未决 ${openObligations.length}`}
                  </span>
                  {closedObligations.length > 0 && (
                    <span className="rounded-full border border-[var(--th-border)] bg-[var(--th-accent-soft)] px-2 py-0.5 text-[12px] font-medium text-[var(--th-accent)]">
                      已结 {closedObligations.length}
                    </span>
                  )}
                </div>

                <div className="flex shrink-0 flex-wrap items-center gap-1.5">
                  <GrimoireButton
                    variant="parchment"
                    size="sm"
                    data-testid="toggle-new-account-form-btn"
                    disabled={ledgerBusyId !== null}
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      setLedgerError(null);
                      setNewAccountOpen((v) => !v);
                    }}
                  >
                    <span className="inline-flex items-center gap-1">
                      <PlusIcon className="h-3.5 w-3.5" />
                      <span>新建账户</span>
                    </span>
                  </GrimoireButton>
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
                      <span>记录契约</span>
                    </span>
                  </GrimoireButton>
                  {!hasLedgerItems && (
                    <button
                      type="button"
                      aria-expanded={true}
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        setNewAccountOpen(false);
                        setNewObligationOpen(false);
                        setLedgerError(null);
                        setObligationsSectionExpanded(false);
                      }}
                      className="inline-flex items-center gap-0.5 rounded-md px-2 py-1 text-[12px] font-medium text-[var(--th-ink-muted)] transition-colors hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-ink-primary)] cursor-pointer"
                    >
                      <span>收起</span>
                    </button>
                  )}
                </div>
              </div>

              {ledgerError && (
                <div
                  data-testid="resource-ledger-error"
                  className="rounded-lg border border-[var(--th-danger)] bg-[var(--th-danger-soft)] px-3 py-2 text-[12.5px] leading-[1.55] text-[var(--th-danger)]"
                >
                  {ledgerError}
                </div>
              )}

              {ledgerResources.length > 0 && (
                <div className="flex flex-wrap items-center gap-2 text-[12px]">
                  {ledgerResources.map((res) => (
                    <span
                      key={res.id}
                      className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--th-border)] bg-[var(--th-bg-surface)] px-2.5 py-1 text-[var(--th-ink-secondary)]"
                    >
                      <span className="font-medium text-[var(--th-ink-primary)]">{res.label}</span>
                      <span className="font-mono text-[var(--th-accent)]">
                        {formatTheaterLedgerQuantity(res.balance, res.unit, res.scale)}
                      </span>
                    </span>
                  ))}
                </div>
              )}

              {/* Compact collapsible "+ 新建资源账户" form */}
              {newAccountOpen && (
                <div
                  data-testid="new-resource-account-form"
                  className="rounded-lg border border-[var(--th-border-strong)] bg-[var(--th-bg-surface)] p-3 space-y-2.5"
                >
                  <div className="text-[12.5px] font-medium text-[var(--th-ink-primary)]">
                    新建资源账户（核销契约时可自动同步扣减余额）
                  </div>
                  <div className="grid grid-cols-1 gap-2 sm:grid-cols-[minmax(0,1fr)_130px_96px]">
                    <input
                      type="text"
                      value={newAccLabel}
                      onChange={(e) => setNewAccLabel(e.target.value)}
                      placeholder="账户名称（如：旅费钱包、宗门贡献）"
                      aria-label="资源账户名称"
                      className="grimoire-ledger-input w-full !py-1.5 text-[12.5px]"
                    />
                    <input
                      type="text"
                      value={newAccBalance}
                      onChange={(e) => setNewAccBalance(e.target.value)}
                      placeholder="初始余额（留空=未知）"
                      aria-label="初始余额"
                      className="grimoire-ledger-input w-full !py-1.5 text-[12.5px] tabular-nums"
                    />
                    <input
                      type="text"
                      value={newAccUnit}
                      onChange={(e) => setNewAccUnit(e.target.value)}
                      placeholder="单位（如 G）"
                      aria-label="账户单位"
                      className="grimoire-ledger-input w-full !py-1.5 text-[12.5px]"
                    />
                  </div>
                  <div className="flex items-center justify-end gap-2">
                    <GrimoireButton
                      variant="parchment"
                      size="sm"
                      disabled={ledgerBusyId === "__create_account__"}
                      onClick={() => {
                        setNewAccountOpen(false);
                        setLedgerError(null);
                      }}
                    >
                      取消
                    </GrimoireButton>
                    <GrimoireButton
                      variant="seal"
                      size="sm"
                      disabled={ledgerBusyId === "__create_account__"}
                      onClick={() => void handleCreateResourceAccount()}
                    >
                      {ledgerBusyId === "__create_account__" ? "创建中…" : "确认建户"}
                    </GrimoireButton>
                  </div>
                </div>
              )}

              {/* Compact collapsible "+ 记录新契约" form */}
              {newObligationOpen && (
                <div
                  data-testid="new-obligation-form"
                  className="rounded-lg border border-[var(--th-border-strong)] bg-[var(--th-bg-surface)] p-3 space-y-2.5"
                >
                  <div className="grid grid-cols-1 gap-2 sm:grid-cols-[minmax(0,1fr)_108px]">
                    <input
                      type="text"
                      value={newObTitle}
                      onChange={(e) => setNewObTitle(e.target.value)}
                      placeholder="契约/事项标题（如：修缮费欠款、月租）"
                      aria-label="契约标题"
                      className="grimoire-ledger-input w-full !py-1.5 text-[12.5px]"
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
                      className="grimoire-ledger-input w-full !py-1.5 text-[12.5px]"
                    />
                    <input
                      type="text"
                      value={newObDebtor}
                      onChange={(e) => setNewObDebtor(e.target.value)}
                      placeholder="债务方（付方）"
                      aria-label="债务方"
                      className="grimoire-ledger-input w-full !py-1.5 text-[12.5px]"
                    />
                  </div>

                  <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
                    <input
                      type="text"
                      value={newObAmount}
                      onChange={(e) => setNewObAmount(e.target.value)}
                      placeholder="剩余数量（留空=未知）"
                      aria-label="剩余数量"
                      className="grimoire-ledger-input w-full !py-1.5 text-[12.5px] tabular-nums"
                    />
                    <input
                      type="text"
                      value={newObUnit}
                      onChange={(e) => setNewObUnit(e.target.value)}
                      placeholder="单位（如 G / 灵石）"
                      aria-label="单位"
                      className="grimoire-ledger-input w-full !py-1.5 text-[12.5px]"
                    />
                    <input
                      type="text"
                      value={newObDueHint}
                      onChange={(e) => setNewObDueHint(e.target.value)}
                      placeholder="期限提示（可选）"
                      aria-label="期限提示"
                      className="grimoire-ledger-input w-full !py-1.5 text-[12.5px]"
                    />
                  </div>

                  {/* Link World Laws / Curated Rules & Offstage Agenda Tags extinguished on settlement */}
                  {linkableRuleOptions.length > 0 && (
                    <div
                      data-testid="new-obligation-world-law-links"
                      className="space-y-1.5 border-t border-[var(--th-border)] pt-2.5"
                    >
                      <div className="text-[12px] font-medium text-[var(--th-ink-secondary)]">
                        结清后自动终止的世界规律（可多选）：
                      </div>
                      <div className="flex flex-wrap gap-1.5">
                        {linkableRuleOptions.map((opt) => {
                          const selected = newObRuleIds.includes(opt.id);
                          return (
                            <button
                              key={opt.id}
                              type="button"
                              aria-pressed={selected}
                              onClick={() =>
                                setNewObRuleIds((prev) =>
                                  prev.includes(opt.id)
                                    ? prev.filter((id) => id !== opt.id)
                                    : [...prev, opt.id],
                                )
                              }
                              className={`rounded-full border px-2.5 py-0.5 text-[12px] transition-colors cursor-pointer ${
                                selected
                                  ? "border-[var(--th-accent)] bg-[var(--th-accent)] text-[var(--th-accent-ink)] font-medium"
                                  : "border-[var(--th-border)] bg-[var(--th-bg-elevated)] text-[var(--th-ink-secondary)] hover:border-[var(--th-border-strong)]"
                              }`}
                            >
                              {selected ? "✓ " : "+ "}
                              {opt.title}
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  )}

                  <div
                    data-testid="new-obligation-agenda-links"
                    className="space-y-1.5 border-t border-[var(--th-border)] pt-2.5"
                  >
                    <div className="text-[12px] font-medium text-[var(--th-ink-secondary)]">
                      结清后终止的关联议程标签（可选）：
                    </div>
                    {linkableAgendaTagOptions.length > 0 && (
                      <div className="flex flex-wrap gap-1.5 pb-1">
                        {linkableAgendaTagOptions.map((item) => {
                          const selected = newObAgendaTags.includes(item.tag);
                          return (
                            <button
                              key={item.tag}
                              type="button"
                              aria-pressed={selected}
                              onClick={() =>
                                setNewObAgendaTags((prev) =>
                                  prev.includes(item.tag)
                                    ? prev.filter((t) => t !== item.tag)
                                    : [...prev, item.tag],
                                )
                              }
                              className={`rounded-full border px-2.5 py-0.5 text-[12px] transition-colors cursor-pointer ${
                                selected
                                  ? "border-[var(--th-accent)] bg-[var(--th-accent)] text-[var(--th-accent-ink)] font-medium"
                                  : "border-[var(--th-border)] bg-[var(--th-bg-elevated)] text-[var(--th-ink-secondary)] hover:border-[var(--th-border-strong)]"
                              }`}
                            >
                              {selected ? "✓ " : "+ "}
                              {item.label}
                            </button>
                          );
                        })}
                      </div>
                    )}
                    <input
                      type="text"
                      value={newObAgendaTagsCustom}
                      onChange={(e) => setNewObAgendaTagsCustom(e.target.value)}
                      placeholder="自定义关联议程标签，逗号分隔（如：催收房租, 索要债款）"
                      aria-label="关联议程标签"
                      className="grimoire-ledger-input w-full !py-1.5 text-[12px]"
                    />
                  </div>

                  <div className="flex items-center justify-end gap-2 pt-1">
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
                <p className="text-[12px] leading-[1.6] text-[var(--th-ink-muted)]">
                  当前分支暂无未决契约或欠款。需要追踪债务、租约或供货约定时，点击上方「+ 记录契约」即可登记并在结清后一键核销。
                </p>
              ) : (
                <div className="space-y-2.5">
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
                        className="rounded-lg border border-[var(--th-border)] bg-[var(--th-bg-surface)] p-3 space-y-2.5"
                      >
                        <div className="flex flex-wrap items-start justify-between gap-2">
                          <div className="min-w-0 flex-1 space-y-1">
                            <div className="flex flex-wrap items-center gap-1.5">
                              <span className="font-semibold text-[13px] text-[var(--th-ink-primary)]">
                                {ob.title}
                              </span>
                              <span className="rounded-md border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-2 py-0.5 text-[11.5px] text-[var(--th-ink-secondary)]">
                                {OBLIGATION_KIND_LABELS[ob.kind] ?? ob.kind}
                              </span>
                              <span className="rounded-full bg-[var(--th-accent-soft)] px-2 py-0.5 text-[11.5px] font-medium text-[var(--th-accent)]">
                                {OBLIGATION_STATUS_LABELS[ob.status] ?? ob.status}
                              </span>
                            </div>
                            <div className="flex flex-wrap items-center gap-x-3 gap-y-0.5 text-[12px] text-[var(--th-ink-muted)]">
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
                            {(ob.extinguishesRuleIds.length > 0 ||
                              ob.extinguishesAgendaTags.length > 0) && (
                              <div className="flex flex-wrap items-center gap-1.5 pt-0.5 text-[11.5px]">
                                {ob.extinguishesRuleIds.map((rid) => (
                                  <span
                                    key={`rl-${rid}`}
                                    className="rounded-md border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-2 py-0.5 text-[var(--th-ink-secondary)]"
                                  >
                                    关联规律：{ruleTitleById.get(rid) ?? rid}
                                  </span>
                                ))}
                                {ob.extinguishesAgendaTags.map((tag) => (
                                  <span
                                    key={`ag-${tag}`}
                                    className="rounded-md border border-[var(--th-border)] bg-[var(--th-accent-soft)] px-2 py-0.5 text-[var(--th-accent)]"
                                  >
                                    关联议程：{tag}
                                  </span>
                                ))}
                              </div>
                            )}
                          </div>

                          <div className="shrink-0 text-right">
                            <div className="text-[11.5px] text-[var(--th-ink-muted)]">剩余</div>
                            <div className="font-mono text-[13px] font-semibold text-[var(--th-accent)]">
                              {formatTheaterLedgerQuantity(ob.remaining, ob.unit, ob.scale)}
                            </div>
                          </div>
                        </div>

                        {/* 1-tap contextual actions */}
                        <div className="flex flex-wrap items-center gap-2 pt-0.5">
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
                            className={`rounded-full border px-3 py-1 text-[12px] font-medium transition-colors cursor-pointer disabled:opacity-45 ${
                              isSettling
                                ? "border-[var(--th-accent)] bg-[var(--th-accent-soft)] text-[var(--th-accent)]"
                                : "border-[var(--th-border)] bg-[var(--th-bg-elevated)] text-[var(--th-ink-secondary)] hover:border-[var(--th-border-strong)] hover:text-[var(--th-ink-primary)]"
                            }`}
                          >
                            部分履约
                          </button>

                          <button
                            type="button"
                            disabled={isBusy}
                            onClick={() => void handleMarkObligationFulfilled(ob)}
                            className="inline-flex items-center gap-1 rounded-full border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-3 py-1 text-[12px] font-medium text-[var(--th-ink-primary)] transition-colors hover:border-[var(--th-accent)] hover:bg-[var(--th-accent-soft)] disabled:opacity-45 cursor-pointer"
                          >
                            <CheckIcon className="h-3.5 w-3.5 shrink-0" />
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
                            className={`rounded-full border px-3 py-1 text-[12px] font-medium transition-colors cursor-pointer disabled:opacity-45 ${
                              isExtending
                                ? "border-[var(--th-accent)] bg-[var(--th-accent-soft)] text-[var(--th-accent)]"
                                : "border-[var(--th-border)] bg-[var(--th-bg-elevated)] text-[var(--th-ink-secondary)] hover:border-[var(--th-border-strong)] hover:text-[var(--th-ink-primary)]"
                            }`}
                          >
                            展期
                          </button>
                        </div>

                        {isSettling && (
                          <div className="flex flex-wrap items-center gap-2 rounded-lg border border-[var(--th-border-strong)] bg-[var(--th-bg-elevated)] p-2.5">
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
                              className="grimoire-ledger-input min-w-[120px] flex-1 !py-1.5 text-[12.5px] tabular-nums"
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
                          <div className="flex flex-wrap items-center gap-2 rounded-lg border border-[var(--th-border-strong)] bg-[var(--th-bg-elevated)] p-2.5">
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
                              className="grimoire-ledger-input min-w-[140px] flex-1 !py-1.5 text-[12.5px]"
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
                <div className="border-t border-[var(--th-border)] pt-2.5 space-y-2">
                  <button
                    type="button"
                    aria-expanded={closedObligationsExpanded}
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      setClosedObligationsExpanded((v) => !v);
                    }}
                    className="flex w-full items-center justify-between text-[12px] font-medium text-[var(--th-ink-muted)] hover:text-[var(--th-ink-primary)] cursor-pointer"
                  >
                    <span>已结清 / 已取消（{closedObligations.length}）</span>
                    <span className="inline-flex items-center gap-1">
                      <span>{closedObligationsExpanded ? "收起" : "展开"}</span>
                      {closedObligationsExpanded ? (
                        <ChevronDownIcon className="h-3.5 w-3.5" />
                      ) : (
                        <ChevronRightIcon className="h-3.5 w-3.5" />
                      )}
                    </span>
                  </button>

                  {closedObligationsExpanded && (
                    <div className="space-y-1.5">
                      {closedObligations.map((ob) => (
                        <div
                          key={ob.id}
                          data-testid="ledger-closed-obligation-card"
                          className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-3 py-2 text-[12px] text-[var(--th-ink-muted)]"
                        >
                          <div className="min-w-0 flex-1 space-y-0.5">
                            <div className="flex flex-wrap items-center gap-1.5">
                              <span className="font-medium text-[var(--th-ink-secondary)] line-through">
                                {ob.title}
                              </span>
                              <span className="rounded-full bg-[var(--th-bg-elevated)] px-2 py-0.5 text-[11.5px] text-[var(--th-ink-secondary)]">
                                {OBLIGATION_STATUS_LABELS[ob.status] ?? ob.status}
                              </span>
                            </div>
                            <div className="text-[12px] text-[var(--th-ink-muted)]">
                              {ob.creditor} → {ob.debtor}
                              {ob.dueHint ? ` · 原期限：${ob.dueHint}` : ""}
                            </div>
                          </div>
                          {ob.settledTotal > 0 && (
                            <span className="shrink-0 font-mono text-[12px] text-[var(--th-ink-secondary)]">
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
          )}
        </div>
      </section>

    </>
  );
};
