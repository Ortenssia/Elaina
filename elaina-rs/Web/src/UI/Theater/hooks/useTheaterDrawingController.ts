import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { commandBus, type ModelCatalogSnapshot } from "../../../Service/commandBus";
import {
  theaterApi,
  type TheaterDrawingConfig,
  type TheaterGenerateCgOptions,
  type TheaterSession,
  type TheaterTurn,
} from "../../../Service/theaterApi";
import { theaterFoley } from "../theaterFoley";

export type RuntimeConfigSnapshot = Awaited<ReturnType<typeof commandBus.getRuntimeConfig>>;

export interface CompatibleDrawingProviderEntry {
  name: string;
  apiType: string;
  protocolLabel: string;
  models: Array<{ id: string; isImage: boolean }>;
}

export interface UseTheaterDrawingControllerParams {
  activeSession: TheaterSession | null;
  activeSessionIdRef: React.MutableRefObject<string | null>;
  setActiveSession: React.Dispatch<React.SetStateAction<TheaterSession | null>>;
  displayedStageTurn: TheaterTurn | null;
  latestStageTurn: TheaterTurn | null;
  runtimeConfig: RuntimeConfigSnapshot | null;
  setRuntimeConfig: React.Dispatch<React.SetStateAction<RuntimeConfigSnapshot | null>>;
  modelCatalog: ModelCatalogSnapshot | null;
  setModelCatalog: React.Dispatch<React.SetStateAction<ModelCatalogSnapshot | null>>;
  setToolkitMenuOpen: React.Dispatch<React.SetStateAction<boolean>>;
  onBeforeOpenStudio: () => boolean;
  showNotice: (msg: string) => void;
}

const DEFAULT_DRAWING_DRAFT: TheaterDrawingConfig = {
  provider: null,
  model: null,
  size: "1536x1024",
  quality: "auto",
  stylePrefix: "",
  promptTemplate: "natural_prose",
  customDistillPrompt: "",
  negativePrompt: "",
  comfyWorkflowId: null,
  chatu8PresetId: null,
  chatu8ImageCount: 3,
  distillPromptWithLlm: true,
  useCardReference: true,
  useVisualContinuity: true,
  visualDnaMap: {},
  distillProvider: null,
  distillModel: null,
  autoBackdrop: false,
  autoCg: false,
};

/**
 * Owns Theater CG studio modal state, drawing provider/Colab GPU config,
 * Visual DNA extraction, st-chatu8 inline illustration planning/rendering,
 * and scene CG generation/overlay controls.
 */
export function useTheaterDrawingController({
  activeSession,
  activeSessionIdRef,
  setActiveSession,
  displayedStageTurn,
  latestStageTurn,
  runtimeConfig,
  setRuntimeConfig,
  modelCatalog,
  setModelCatalog,
  setToolkitMenuOpen,
  onBeforeOpenStudio,
  showNotice,
}: UseTheaterDrawingControllerParams) {
  const [cgOverlayPath, setCgOverlayPath] = useState<string | null>(null);
  const [cgGenerating, setCgGenerating] = useState(false);
  const [inlineCgPlanning, setInlineCgPlanning] = useState(false);
  const [inlineCgBusyId, setInlineCgBusyId] = useState<string | null>(null);
  const [cgStudioOpen, setCgStudioOpen] = useState(false);
  const [cgDraftingPrompt, setCgDraftingPrompt] = useState(false);
  const [cgPromptDraft, setCgPromptDraft] = useState("");
  const [cgPromptTurnId, setCgPromptTurnId] = useState<string | null>(null);
  const [cgPromptUsedLlm, setCgPromptUsedLlm] = useState(false);
  const [cgPromptWarning, setCgPromptWarning] = useState<string | null>(null);
  const [savingDrawingCfg, setSavingDrawingCfg] = useState(false);
  const [extractingVisualDna, setExtractingVisualDna] = useState(false);
  const [drawingDraft, setDrawingDraft] = useState<TheaterDrawingConfig>(() => ({
    ...DEFAULT_DRAWING_DRAFT,
    visualDnaMap: {},
  }));

  const compatibleDrawingProviders = useMemo<CompatibleDrawingProviderEntry[]>(() => {
    const allowed = new Set(["openai_chat", "openai_responses", "gemini", "vertex_ai", "comfyui"]);
    const entries: CompatibleDrawingProviderEntry[] = [
      {
        name: "__colab_comfy__",
        apiType: "comfyui",
        protocolLabel: "☁ Colab 云端托管（L4+ 自动抢卡）",
        models: [{ id: "colab_anima_managed", isImage: true }],
      },
    ];
    for (const [provName, provCfg] of Object.entries(runtimeConfig?.providers ?? {})) {
      const apiType = provCfg.api_type ?? "openai_chat";
      if (!allowed.has(apiType)) continue;
      const protocolLabel =
        apiType === "comfyui"
          ? "ComfyUI 工作流"
          : apiType === "vertex_ai"
            ? "Vertex AI 原生"
            : apiType === "gemini"
              ? "Gemini 原生"
              : apiType === "openai_responses"
                ? "OpenAI Responses"
                : "OpenAI 兼容";
      const rawCat = modelCatalog?.providers?.[provName]?.models ?? [];
      const seen = new Map<string, boolean>();
      for (const m of rawCat) {
        if (!m.id?.trim()) continue;
        const isImage =
          (m.capabilities ?? []).includes("capability.image_generation") ||
          /image|imagen|dall-e|flux|sdxl|seedream|kontext/i.test(m.id);
        seen.set(m.id.trim(), isImage);
      }
      if (runtimeConfig?.image_primary?.provider === provName && runtimeConfig.image_primary.model) {
        if (!seen.has(runtimeConfig.image_primary.model)) {
          seen.set(runtimeConfig.image_primary.model, true);
        }
      }
      if (drawingDraft.provider === provName && drawingDraft.model) {
        if (!seen.has(drawingDraft.model)) {
          seen.set(drawingDraft.model, true);
        }
      }
      const sorted = Array.from(seen.entries())
        .map(([id, isImage]) => ({ id, isImage }))
        .sort((a, b) => Number(b.isImage) - Number(a.isImage) || a.id.localeCompare(b.id));
      entries.push({ name: provName, apiType, protocolLabel, models: sorted });
    }
    return entries;
  }, [runtimeConfig, modelCatalog, drawingDraft.provider, drawingDraft.model]);

  const lastSyncedDrawingSigRef = useRef<{
    sessionId: string | null;
    drawingJson: string;
  } | null>(null);

  useEffect(() => {
    if (!activeSession) {
      lastSyncedDrawingSigRef.current = null;
      return;
    }
    const d = activeSession.drawing;
    const nextDraft: TheaterDrawingConfig = {
      provider: d?.provider ?? null,
      model: d?.model ?? null,
      size: d?.size ?? "1536x1024",
      quality: d?.quality ?? "auto",
      stylePrefix: d?.stylePrefix ?? "",
      promptTemplate: d?.promptTemplate ?? "natural_prose",
      customDistillPrompt: d?.customDistillPrompt ?? "",
      negativePrompt: d?.negativePrompt ?? "",
      comfyWorkflowId: d?.comfyWorkflowId ?? null,
      chatu8PresetId: d?.chatu8PresetId ?? null,
      chatu8ImageCount: d?.chatu8ImageCount ?? 3,
      distillPromptWithLlm: d?.distillPromptWithLlm ?? true,
      useCardReference: d?.useCardReference ?? true,
      useVisualContinuity: d?.useVisualContinuity ?? true,
      visualDnaMap: d?.visualDnaMap ? { ...d.visualDnaMap } : {},
      distillProvider: d?.distillProvider ?? null,
      distillModel: d?.distillModel ?? null,
      autoBackdrop: d?.autoBackdrop ?? false,
      autoCg: d?.autoCg ?? false,
    };
    const drawingJson = JSON.stringify(nextDraft);
    const prev = lastSyncedDrawingSigRef.current;
    if (prev && prev.sessionId === activeSession.id && prev.drawingJson === drawingJson) {
      return;
    }
    lastSyncedDrawingSigRef.current = { sessionId: activeSession.id, drawingJson };
    setDrawingDraft(nextDraft);
  }, [activeSession?.id, activeSession?.drawing]);

  const handleDraftCgPrompt = useCallback(
    async (
      explicitTurnId?: string,
      overrides?: {
        promptTemplate?: string;
        stylePrefix?: string;
        customDistillPrompt?: string;
      },
    ) => {
      const targetTurnId = explicitTurnId ?? (displayedStageTurn ?? latestStageTurn)?.id;
      if (!activeSession || !targetTurnId || cgDraftingPrompt) return;
      const capturedSessionId = activeSession.id;
      setCgDraftingPrompt(true);
      setCgPromptWarning(null);
      try {
        const res = await theaterApi.draftCgPrompt(capturedSessionId, targetTurnId, overrides);
        if (activeSessionIdRef.current !== capturedSessionId) return;
        setCgPromptDraft(res.prompt);
        setCgPromptTurnId(targetTurnId);
        setCgPromptUsedLlm(res.usedLlm);
        setCgPromptWarning(res.warning ?? null);
      } catch (err) {
        if (activeSessionIdRef.current === capturedSessionId) {
          showNotice(`提炼画面描述失败：${String(err)}`);
        }
      } finally {
        setCgDraftingPrompt(false);
      }
    },
    [activeSession, activeSessionIdRef, displayedStageTurn, latestStageTurn, cgDraftingPrompt, showNotice],
  );

  const handleOpenCgStudio = useCallback(async () => {
    const targetTurn = displayedStageTurn ?? latestStageTurn;
    if (!activeSession || !targetTurn) return;
    if (!onBeforeOpenStudio()) return;
    theaterFoley.playClick("brass");
    setCgStudioOpen(true);
    // Refresh runtime config & model catalog so newly added providers/models appear immediately
    void Promise.all([
      commandBus.getRuntimeConfig().catch(() => null),
      commandBus.getModelCatalog().catch(() => null),
    ]).then(([cfg, cat]) => {
      if (cfg) setRuntimeConfig(cfg);
      if (cat) setModelCatalog(cat);
    });
    if (cgPromptTurnId !== targetTurn.id || !cgPromptDraft.trim()) {
      void handleDraftCgPrompt(targetTurn.id);
    }
  }, [
    activeSession,
    displayedStageTurn,
    latestStageTurn,
    onBeforeOpenStudio,
    setRuntimeConfig,
    setModelCatalog,
    cgPromptTurnId,
    cgPromptDraft,
    handleDraftCgPrompt,
  ]);

  const handleSaveDrawingConfig = useCallback(
    async (silent = false) => {
      if (!activeSession || savingDrawingCfg) return;
      const capturedSessionId = activeSession.id;
      setSavingDrawingCfg(true);
      try {
        const updated = await theaterApi.updateSettings(capturedSessionId, {
          drawing: drawingDraft,
        });
        if (activeSessionIdRef.current !== capturedSessionId) return;
        setActiveSession(updated);
        if (!silent) {
          theaterFoley.playWaxSeal();
          showNotice("已保存本篇插画配置");
        }
      } catch (err) {
        if (!silent && activeSessionIdRef.current === capturedSessionId) {
          showNotice(`保存插画配置失败：${String(err)}`);
        }
        throw err;
      } finally {
        setSavingDrawingCfg(false);
      }
    },
    [activeSession, activeSessionIdRef, savingDrawingCfg, drawingDraft, setActiveSession, showNotice],
  );

  const handleExtractVisualDna = useCallback(async () => {
    if (!activeSession || extractingVisualDna) return;
    const capturedSessionId = activeSession.id;
    setExtractingVisualDna(true);
    try {
      const res = await theaterApi.extractVisualDna(capturedSessionId);
      if (activeSessionIdRef.current !== capturedSessionId) return;
      setActiveSession(res.session);
      setDrawingDraft((prev) => ({
        ...prev,
        visualDnaMap: { ...(res.visualDnaMap ?? {}) },
      }));
      theaterFoley.playWaxSeal();
      showNotice(
        `已提取 ${res.extractedCount} 位角色的固定外观 DNA${res.model ? `（${res.model}）` : ""}`,
      );
    } catch (err) {
      if (activeSessionIdRef.current === capturedSessionId) {
        showNotice(`提取角色外观 DNA 失败：${String(err)}`);
      }
      throw err;
    } finally {
      setExtractingVisualDna(false);
    }
  }, [activeSession, activeSessionIdRef, extractingVisualDna, setActiveSession, showNotice]);

  const handleGenerateCg = useCallback(
    async (opts?: TheaterGenerateCgOptions) => {
      const targetTurn = displayedStageTurn ?? latestStageTurn;
      if (!activeSession || !targetTurn || cgGenerating) return;
      const capturedSessionId = activeSession.id;
      theaterFoley.playClick("brass");
      setToolkitMenuOpen(false);
      setCgGenerating(true);
      try {
        const res = await theaterApi.generateCg(capturedSessionId, targetTurn.id, opts);
        if (activeSessionIdRef.current !== capturedSessionId) return;
        if (res.imagePath) {
          setCgStudioOpen(false);
          setCgOverlayPath(res.imagePath);
          const reloaded = await theaterApi.getSession(capturedSessionId);
          if (activeSessionIdRef.current !== capturedSessionId) return;
          setActiveSession(reloaded);
          showNotice(
            res.status === "cache_hit"
              ? "已加载本幕缓存插画"
              : `已绘就本幕插画并镶入书页${res.model ? `（${res.model}）` : ""}`,
          );
        } else {
          showNotice(res.detail ?? "请先在插画工坊或魔力回路中选择绘图模型");
        }
      } catch (err) {
        if (activeSessionIdRef.current === capturedSessionId) {
          showNotice(`插画绘制失败：${String(err)}`);
        }
      } finally {
        setCgGenerating(false);
      }
    },
    [
      activeSession,
      activeSessionIdRef,
      displayedStageTurn,
      latestStageTurn,
      cgGenerating,
      setToolkitMenuOpen,
      setActiveSession,
      showNotice,
    ],
  );

  const handlePlanInlineIllustrations = useCallback(
    async (opts?: { presetId?: string; imageCount?: number; userRequirement?: string }) => {
      const targetTurn = displayedStageTurn ?? latestStageTurn;
      if (!activeSession || !targetTurn || inlineCgPlanning) return;
      const capturedSessionId = activeSession.id;
      theaterFoley.playClick("brass");
      setInlineCgPlanning(true);
      try {
        const res = await theaterApi.planInlineIllustrations(capturedSessionId, targetTurn.id, opts);
        if (activeSessionIdRef.current !== capturedSessionId) return;
        setActiveSession(res.session);
        showNotice(
          `已按 st-chatu8 预设规划 ${res.illustrations.length} 张段落插图（命中 ${res.triggeredEntries} 条触发词规则）`,
        );
      } catch (err) {
        if (activeSessionIdRef.current === capturedSessionId) {
          showNotice(`多图分镜规划失败：${String(err)}`);
        }
      } finally {
        setInlineCgPlanning(false);
      }
    },
    [activeSession, activeSessionIdRef, displayedStageTurn, latestStageTurn, inlineCgPlanning, setActiveSession, showNotice],
  );

  const handleRenderInlineIllustration = useCallback(
    async (illustrationId: string, force = false) => {
      const targetTurn = displayedStageTurn ?? latestStageTurn;
      if (!activeSession || !targetTurn || inlineCgBusyId) return;
      const capturedSessionId = activeSession.id;
      theaterFoley.playClick("brass");
      setInlineCgBusyId(illustrationId);
      try {
        const res = await theaterApi.renderInlineIllustration(
          capturedSessionId,
          targetTurn.id,
          illustrationId,
          {
            force,
            provider: drawingDraft.provider,
            model: drawingDraft.model,
            comfyWorkflowId: drawingDraft.comfyWorkflowId,
            negativePrompt: drawingDraft.negativePrompt,
            useCardReference: drawingDraft.useCardReference,
          },
        );
        if (activeSessionIdRef.current !== capturedSessionId) return;
        setActiveSession(res.session);
        showNotice("已绘就该段落内嵌插画");
      } catch (err) {
        if (activeSessionIdRef.current === capturedSessionId) {
          const fresh = await theaterApi.getSession(capturedSessionId).catch(() => null);
          if (fresh && activeSessionIdRef.current === capturedSessionId) {
            setActiveSession(fresh);
          }
          showNotice(`段落插画绘制失败：${String(err)}`);
        }
      } finally {
        setInlineCgBusyId(null);
      }
    },
    [
      activeSession,
      activeSessionIdRef,
      displayedStageTurn,
      latestStageTurn,
      inlineCgBusyId,
      drawingDraft,
      setActiveSession,
      showNotice,
    ],
  );

  const handleRenderAllInlineIllustrations = useCallback(async () => {
    const targetTurn = displayedStageTurn ?? latestStageTurn;
    if (!activeSession || !targetTurn || inlineCgBusyId) return;
    const capturedSessionId = activeSession.id;
    theaterFoley.playClick("brass");
    setInlineCgBusyId("*");
    setCgStudioOpen(false);
    try {
      const res = await theaterApi.renderInlineIllustration(
        capturedSessionId,
        targetTurn.id,
        "*",
      );
      if (activeSessionIdRef.current !== capturedSessionId) return;
      setActiveSession(res.session);
      showNotice(
        `本幕内嵌插图绘制完成：成功 ${res.rendered ?? 0} 张${res.failed ? `，失败 ${res.failed} 张` : ""}`,
      );
    } catch (err) {
      if (activeSessionIdRef.current === capturedSessionId) {
        showNotice(`批量绘制内嵌插图失败：${String(err)}`);
      }
    } finally {
      setInlineCgBusyId(null);
    }
  }, [activeSession, activeSessionIdRef, displayedStageTurn, latestStageTurn, inlineCgBusyId, setActiveSession, showNotice]);

  const handleDeleteInlineIllustration = useCallback(
    async (illustrationId: string) => {
      const targetTurn = displayedStageTurn ?? latestStageTurn;
      if (!activeSession || !targetTurn) return;
      const capturedSessionId = activeSession.id;
      try {
        const updated = await theaterApi.deleteInlineIllustration(
          capturedSessionId,
          targetTurn.id,
          illustrationId,
        );
        if (activeSessionIdRef.current !== capturedSessionId) return;
        setActiveSession(updated);
      } catch (err) {
        if (activeSessionIdRef.current === capturedSessionId) {
          showNotice(`移除插图失败：${String(err)}`);
        }
      }
    },
    [activeSession, activeSessionIdRef, displayedStageTurn, latestStageTurn, setActiveSession, showNotice],
  );

  return {
    cgOverlayPath,
    setCgOverlayPath,
    cgGenerating,
    inlineCgPlanning,
    inlineCgBusyId,
    cgStudioOpen,
    setCgStudioOpen,
    cgDraftingPrompt,
    cgPromptDraft,
    setCgPromptDraft,
    cgPromptUsedLlm,
    cgPromptWarning,
    savingDrawingCfg,
    extractingVisualDna,
    drawingDraft,
    setDrawingDraft,
    compatibleDrawingProviders,
    handleDraftCgPrompt,
    handleOpenCgStudio,
    handleSaveDrawingConfig,
    handleExtractVisualDna,
    handleGenerateCg,
    handlePlanInlineIllustrations,
    handleRenderInlineIllustration,
    handleRenderAllInlineIllustrations,
    handleDeleteInlineIllustration,
  };
}
