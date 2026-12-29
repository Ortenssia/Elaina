import { useCallback, useEffect, useMemo, useState } from "react";
import {
  THEATER_PERSONA_CARD_NATIVE_ID,
  theaterApi,
  type TheaterCharacterCard,
  type TheaterPersonaAnalyzerConfig,
  type TheaterPersonaDossierGroup,
  type TheaterSession,
  type TheaterStateSnapshot,
  type TheaterUserPersona,
} from "../../../Service/theaterApi";
import { formatPersonaAnalyzerError } from "../persona/formatPersonaAnalyzerError";
import { theaterFoley } from "../theaterFoley";

export interface CardPersonaPreferenceEntry {
  personaId?: string | null;
  userNameOverride?: string | null;
}

type SnapshotWithCardPersonaPrefs = TheaterStateSnapshot & {
  cardPersonaPrefs?: Record<string, string | CardPersonaPreferenceEntry | null | undefined>;
};

export interface UseTheaterPersonaStateParams {
  theaterSnapshot: TheaterStateSnapshot | null;
  activeSession: TheaterSession | null;
  activeSessionIdRef: React.MutableRefObject<string | null>;
  activeCard: TheaterCharacterCard | null;
  setActiveSession: React.Dispatch<React.SetStateAction<TheaterSession | null>>;
  refreshTheaterCatalog: () => Promise<void>;
  showNotice: (msg: string) => void;
}

function normalizeCardPersonaPref(
  raw: string | CardPersonaPreferenceEntry | null | undefined,
): CardPersonaPreferenceEntry | null {
  if (!raw) return null;
  if (typeof raw === "string") {
    const trimmed = raw.trim();
    return trimmed ? { personaId: trimmed } : null;
  }
  const personaId = raw.personaId?.trim() || null;
  const userNameOverride = raw.userNameOverride?.trim() || null;
  if (!personaId && !userNameOverride) return null;
  return { personaId, userNameOverride };
}

/**
 * Single frontend source of truth for Theater player persona derivation,
 * persona CRUD, per-session persona / userNameOverride switching,
 * card-persona preferences, and Dynamic Persona Analyzer actions.
 */
export function useTheaterPersonaState({
  theaterSnapshot,
  activeSession,
  activeSessionIdRef,
  activeCard,
  setActiveSession,
  refreshTheaterCatalog,
  showNotice,
}: UseTheaterPersonaStateParams) {
  const [notePersonaDraft, setNotePersonaDraft] = useState<string>("");
  const [noteUserNameOverrideDraft, setNoteUserNameOverrideDraft] = useState<string>("");
  const [runningAnalyzerSessionIds, setRunningAnalyzerSessionIds] = useState<Set<string>>(
    () => new Set(),
  );
  const [cancellingAnalyzerSessionIds, setCancellingAnalyzerSessionIds] = useState<Set<string>>(
    () => new Set(),
  );
  const [personaAnalyzerSaving, setPersonaAnalyzerSaving] = useState(false);

  const markPersonaAnalyzerRunning = useCallback((sessionId: string, running: boolean) => {
    if (!sessionId) return;
    setRunningAnalyzerSessionIds((prev) => {
      const has = prev.has(sessionId);
      if (running && has) return prev;
      if (!running && !has) return prev;
      const next = new Set(prev);
      if (running) next.add(sessionId);
      else next.delete(sessionId);
      return next;
    });
    if (!running) {
      setCancellingAnalyzerSessionIds((prev) => {
        if (!prev.has(sessionId)) return prev;
        const next = new Set(prev);
        next.delete(sessionId);
        return next;
      });
    }
  }, []);

  const setPersonaAnalyzerRunning: React.Dispatch<React.SetStateAction<boolean>> = useCallback(
    (action) => {
      const sid = activeSessionIdRef.current;
      if (!sid) return;
      setRunningAnalyzerSessionIds((prev) => {
        const cur = prev.has(sid);
        const nextVal = typeof action === "function" ? action(cur) : action;
        if (nextVal === cur) return prev;
        const next = new Set(prev);
        if (nextVal) next.add(sid);
        else next.delete(sid);
        return next;
      });
    },
    [activeSessionIdRef],
  );

  const personaAnalyzerRunning = Boolean(
    activeSession?.id && runningAnalyzerSessionIds.has(activeSession.id),
  );
  const personaAnalyzerCancelling = Boolean(
    activeSession?.id && cancellingAnalyzerSessionIds.has(activeSession.id),
  );

  const personas = useMemo<TheaterUserPersona[]>(
    () => theaterSnapshot?.personas ?? [],
    [theaterSnapshot?.personas],
  );

  const defaultPersonaId = theaterSnapshot?.defaultPersonaId ?? null;

  const cardPersonaPrefsMap = useMemo(() => {
    const raw = (theaterSnapshot as SnapshotWithCardPersonaPrefs | null)?.cardPersonaPrefs;
    return raw && typeof raw === "object" ? raw : null;
  }, [theaterSnapshot]);

  const resolvePreferredPersonaForCard = useCallback(
    (cardId: string | null | undefined): CardPersonaPreferenceEntry | null => {
      if (!cardId || !cardPersonaPrefsMap) return null;
      return normalizeCardPersonaPref(cardPersonaPrefsMap[cardId]);
    },
    [cardPersonaPrefsMap],
  );

  const activeCardPersonaPref = useMemo(
    () => resolvePreferredPersonaForCard(activeCard?.id),
    [resolvePreferredPersonaForCard, activeCard?.id],
  );

  const activePersona = useMemo<TheaterUserPersona | null>(() => {
    const pid = activeSession?.personaId ?? activeCardPersonaPref?.personaId ?? null;
    if (pid === THEATER_PERSONA_CARD_NATIVE_ID) {
      return null;
    }
    if (pid) {
      const found = personas.find((p) => p.id === pid);
      if (found) return found;
    }
    if (defaultPersonaId) {
      const defFound = personas.find((p) => p.id === defaultPersonaId);
      if (defFound) return defFound;
    }
    return personas[0] ?? null;
  }, [activeSession?.personaId, activeCardPersonaPref?.personaId, personas, defaultPersonaId]);

  const activePersonaName = useMemo(() => {
    const customName = activeSession?.userNameOverride?.trim();
    if (customName) return customName;
    const pid = activeSession?.personaId;
    if (pid && pid !== THEATER_PERSONA_CARD_NATIVE_ID) {
      const found = personas.find((p) => p.id === pid);
      if (found?.name?.trim()) return found.name.trim();
    }
    const defFound = defaultPersonaId
      ? personas.find((p) => p.id === defaultPersonaId)
      : undefined;
    return defFound?.name?.trim() || personas[0]?.name?.trim() || "旅人";
  }, [
    activeSession?.userNameOverride,
    activeSession?.personaId,
    defaultPersonaId,
    personas,
  ]);

  useEffect(() => {
    if (!activeSession) return;
    setNotePersonaDraft(activeSession.personaId ?? "");
    setNoteUserNameOverrideDraft(activeSession.userNameOverride ?? "");
  }, [activeSession?.id, activeSession?.personaId, activeSession?.userNameOverride]);

  const handleSelectPersona = useCallback(
    async (personaId: string | null) => {
      if (!activeSession) return;
      const capturedSessionId = activeSession.id;
      const normalized = personaId?.trim() ? personaId.trim() : null;
      try {
        theaterFoley.playClick("soft");
        const updated = await theaterApi.updateSettings(capturedSessionId, {
          personaId: normalized,
        });
        if (activeSessionIdRef.current === capturedSessionId) {
          setActiveSession(updated);
          setNotePersonaDraft(updated.personaId ?? "");
        }
        await refreshTheaterCatalog();
        if (activeSessionIdRef.current !== capturedSessionId) return;
        if (normalized === THEATER_PERSONA_CARD_NATIVE_ID) {
          showNotice("已切换为「角色卡原生主角」人设");
        } else if (normalized) {
          const matched = personas.find((p) => p.id === normalized);
          showNotice(matched ? `已切换本篇人设为「${matched.name}」` : "已更新本篇人设");
        } else {
          showNotice("已恢复跟随全局默认人设");
        }
      } catch (err) {
        if (activeSessionIdRef.current === capturedSessionId) {
          showNotice(`切换人设失败：${String(err)}`);
        }
      }
    },
    [activeSession, activeSessionIdRef, personas, refreshTheaterCatalog, setActiveSession, showNotice],
  );

  const handleSaveUserNameOverride = useCallback(
    async (userNameOverride: string | null) => {
      if (!activeSession) return;
      const capturedSessionId = activeSession.id;
      const normalized = userNameOverride?.trim() ? userNameOverride.trim() : null;
      try {
        theaterFoley.playWaxSeal();
        const updated = await theaterApi.updateSettings(capturedSessionId, {
          userNameOverride: normalized,
        });
        if (activeSessionIdRef.current === capturedSessionId) {
          setActiveSession(updated);
          setNoteUserNameOverrideDraft(updated.userNameOverride ?? "");
        }
        await refreshTheaterCatalog();
        if (activeSessionIdRef.current !== capturedSessionId) return;
        showNotice(
          normalized
            ? `已将本篇主角称呼设为「${normalized}」`
            : "已清除本篇主角称呼覆盖",
        );
      } catch (err) {
        if (activeSessionIdRef.current === capturedSessionId) {
          showNotice(`保存主角称呼失败：${String(err)}`);
        }
      }
    },
    [activeSession, activeSessionIdRef, refreshTheaterCatalog, setActiveSession, showNotice],
  );

  const handleSavePersona = useCallback(
    async (persona: TheaterUserPersona) => {
      try {
        theaterFoley.playWaxSeal();
        const saved = await theaterApi.savePersona(persona);
        await refreshTheaterCatalog();
        showNotice(`已保存人设「${saved.name}」`);
        return saved;
      } catch (err) {
        showNotice(`保存人设失败：${String(err)}`);
        return null;
      }
    },
    [refreshTheaterCatalog, showNotice],
  );

  const handleDeletePersona = useCallback(
    async (personaId: string) => {
      try {
        theaterFoley.playClick("soft");
        await theaterApi.deletePersona(personaId);
        await refreshTheaterCatalog();
        showNotice("已删除人设");
        return true;
      } catch (err) {
        showNotice(`删除人设失败：${String(err)}`);
        return false;
      }
    },
    [refreshTheaterCatalog, showNotice],
  );

  const handleSetDefaultPersona = useCallback(
    async (personaId: string) => {
      try {
        theaterFoley.playClick("soft");
        await theaterApi.setDefaultPersona(personaId);
        await refreshTheaterCatalog();
        const matched = personas.find((p) => p.id === personaId);
        showNotice(matched ? `已将「${matched.name}」设为默认人设` : "已更新默认人设");
        return true;
      } catch (err) {
        showNotice(`设置默认人设失败：${String(err)}`);
        return false;
      }
    },
    [personas, refreshTheaterCatalog, showNotice],
  );

  const handleUpdatePersonaAnalyzer = useCallback(
    async (payload: {
      enabled?: boolean;
      config?: TheaterPersonaAnalyzerConfig;
      initDefault?: boolean;
      importRubyJson?: string;
    }) => {
      if (!activeSession) return;
      const capturedSessionId = activeSession.id;
      setPersonaAnalyzerSaving(true);
      try {
        const res = await theaterApi.updatePersonaAnalyzer({
          sessionId: capturedSessionId,
          ...payload,
        });
        if (activeSessionIdRef.current !== capturedSessionId) return;
        if (res?.session) {
          setActiveSession(res.session);
        }
        if (payload.importRubyJson) {
          showNotice("已导入 RUBY 动态人设模板并应用到当前篇章");
        } else if (payload.initDefault) {
          showNotice("已应用通用默认动态人设模板");
        }
      } catch (err) {
        if (activeSessionIdRef.current === capturedSessionId) {
          showNotice(`更新动态人设配置失败：${String(err)}`);
        }
      } finally {
        setPersonaAnalyzerSaving(false);
      }
    },
    [activeSession, activeSessionIdRef, setActiveSession, showNotice],
  );

  const handleRunPersonaAnalyzer = useCallback(
    async (taskId?: string) => {
      if (!activeSession || personaAnalyzerRunning) return;
      const capturedSessionId = activeSession.id;
      markPersonaAnalyzerRunning(capturedSessionId, true);
      try {
        const res = await theaterApi.runPersonaAnalyzer({
          sessionId: capturedSessionId,
          taskId,
        });
        if (activeSessionIdRef.current !== capturedSessionId) return;
        if (res?.session) {
          setActiveSession(res.session);
        }
        const ranCount = typeof res?.ranCount === "number" ? res.ranCount : 0;
        if (res?.cancelled) {
          showNotice(
            ranCount > 0
              ? `已中止动态人设分析（已保留 ${ranCount} 项完成结果）`
              : "已中止动态人设分析",
          );
        } else {
          showNotice(`动态人设分析完成（更新 ${ranCount || 1} 项任务）`);
        }
      } catch (err) {
        if (activeSessionIdRef.current === capturedSessionId) {
          const rawErr = err instanceof Error ? err.message : String(err);
          const friendlyMsg = formatPersonaAnalyzerError(rawErr).message || "未知错误";
          showNotice(`执行动态人设分析失败：${friendlyMsg}`);
        }
      } finally {
        markPersonaAnalyzerRunning(capturedSessionId, false);
      }
    },
    [
      activeSession,
      activeSessionIdRef,
      markPersonaAnalyzerRunning,
      personaAnalyzerRunning,
      setActiveSession,
      showNotice,
    ],
  );

  const handleCancelPersonaAnalyzer = useCallback(async () => {
    if (!activeSession) return;
    const capturedSessionId = activeSession.id;
    if (cancellingAnalyzerSessionIds.has(capturedSessionId)) return;
    setCancellingAnalyzerSessionIds((prev) => {
      if (prev.has(capturedSessionId)) return prev;
      const next = new Set(prev);
      next.add(capturedSessionId);
      return next;
    });
    try {
      const res = await theaterApi.cancelPersonaAnalyzer(capturedSessionId);
      if (activeSessionIdRef.current !== capturedSessionId) return;
      if (res?.cancelled) {
        showNotice("已发送中止请求");
      } else {
        markPersonaAnalyzerRunning(capturedSessionId, false);
        showNotice("已中止动态人设分析");
      }
    } catch (err) {
      setCancellingAnalyzerSessionIds((prev) => {
        if (!prev.has(capturedSessionId)) return prev;
        const next = new Set(prev);
        next.delete(capturedSessionId);
        return next;
      });
      if (activeSessionIdRef.current === capturedSessionId) {
        showNotice(`中止动态人设分析失败：${String(err)}`);
      }
    }
  }, [
    activeSession,
    activeSessionIdRef,
    cancellingAnalyzerSessionIds,
    markPersonaAnalyzerRunning,
    showNotice,
  ]);

  const handleUpdatePersonaDossierEntry = useCallback(
    async (payload: {
      entryId: string;
      title?: string;
      content?: string;
      group?: TheaterPersonaDossierGroup;
      enabled?: boolean;
      constant?: boolean;
      extraKeys?: string[];
      delete?: boolean;
    }) => {
      if (!activeSession) return;
      const capturedSessionId = activeSession.id;
      setPersonaAnalyzerSaving(true);
      try {
        const res = await theaterApi.updatePersonaDossierEntry({
          sessionId: capturedSessionId,
          ...payload,
        });
        if (activeSessionIdRef.current !== capturedSessionId) return;
        if (res?.session) {
          setActiveSession(res.session);
        }
        if (payload.delete) {
          showNotice("已从当前分支移除该动态人设条目");
        }
      } catch (err) {
        if (activeSessionIdRef.current === capturedSessionId) {
          showNotice(`更新动态人设条目失败：${String(err)}`);
        }
      } finally {
        setPersonaAnalyzerSaving(false);
      }
    },
    [activeSession, activeSessionIdRef, setActiveSession, showNotice],
  );

  return {
    personas,
    defaultPersonaId,
    activePersona,
    activePersonaName,
    activeCardPersonaPref,
    resolvePreferredPersonaForCard,
    notePersonaDraft,
    setNotePersonaDraft,
    noteUserNameOverrideDraft,
    setNoteUserNameOverrideDraft,
    handleSelectPersona,
    handleSaveUserNameOverride,
    handleSavePersona,
    handleDeletePersona,
    handleSetDefaultPersona,
    personaAnalyzerRunning,
    personaAnalyzerCancelling,
    setPersonaAnalyzerRunning,
    markPersonaAnalyzerRunning,
    personaAnalyzerSaving,
    handleUpdatePersonaAnalyzer,
    handleRunPersonaAnalyzer,
    handleCancelPersonaAnalyzer,
    handleUpdatePersonaDossierEntry,
  };
}
