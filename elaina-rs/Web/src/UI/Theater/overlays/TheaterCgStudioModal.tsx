import React, { useCallback, useEffect, useRef, useState } from "react";
import {
  MANAGED_COLAB_PROVIDER_ID,
  MANAGED_COLAB_WORKFLOW_ID,
  theaterApi,
  type Chatu8PresetSummary,
  type ComfyProbeResult,
  type ComfyWorkflowSummary,
  type TheaterDrawingConfig,
  type TheaterDrawingPromptTemplate,
} from "../../../Service/theaterApi";
import { GrimoireButton, GrimoireCheckbox } from "../../Grimoire/GrimoireControls";
import { Select } from "../../ui/select";
import { theaterFoley } from "../theaterFoley";
import { TheaterColabGpuPanel } from "./TheaterColabGpuPanel";

export interface CompatibleDrawingProviderItem {
  name: string;
  apiType: string;
  protocolLabel: string;
  models: Array<{ id: string; isImage: boolean }>;
}

const DEFAULT_ANIME_NEGATIVE_PROMPT =
  "lowres, bad anatomy, bad hands, text, error, missing fingers, extra digit, fewer digits, cropped, worst quality, low quality, normal quality, jpeg artifacts, signature, watermark, username, blurry";

export interface TheaterCgStudioModalProps {
  displayedPageRoman: string;
  hasExistingCg: boolean;
  drawingDraft: TheaterDrawingConfig;
  setDrawingDraft: React.Dispatch<React.SetStateAction<TheaterDrawingConfig>>;
  compatibleDrawingProviders: CompatibleDrawingProviderItem[];
  availableChatModelGroups?: Array<{ provider: string; models: string[] }>;
  summaryModelHint?: string | null;
  globalImagePrimary?: { provider?: string; model?: string } | null;
  cgPromptDraft: string;
  setCgPromptDraft: (v: string) => void;
  cgPromptUsedLlm: boolean;
  cgPromptWarning?: string | null;
  cgDraftingPrompt: boolean;
  cgGenerating: boolean;
  savingDrawingCfg: boolean;
  extractingVisualDna?: boolean;
  inlinePlanning?: boolean;
  inlineRenderingAll?: boolean;
  inlineIllustrationCount?: number;
  inlinePendingCount?: number;
  onDraftPrompt: (
    explicitTurnId?: string,
    overrides?: {
      promptTemplate?: string;
      stylePrefix?: string;
      customDistillPrompt?: string;
    },
  ) => Promise<void>;
  onSaveConfig: (silent?: boolean) => Promise<void>;
  onExtractVisualDna?: () => Promise<void>;
  onGenerateCg: (opts: {
    prompt?: string;
    negativePrompt?: string;
    force?: boolean;
    size?: string;
    quality?: string;
    provider?: string | null;
    model?: string | null;
    comfyWorkflowId?: string | null;
    useCardReference?: boolean;
  }) => Promise<void>;
  onPlanInlineIllustrations?: (opts?: {
    presetId?: string;
    imageCount?: number;
    userRequirement?: string;
  }) => Promise<void>;
  onRenderAllInlineIllustrations?: () => Promise<void>;
  onClose: () => void;
}

export const TheaterCgStudioModal: React.FC<TheaterCgStudioModalProps> = ({
  displayedPageRoman,
  hasExistingCg,
  drawingDraft,
  setDrawingDraft,
  compatibleDrawingProviders,
  availableChatModelGroups = [],
  summaryModelHint = null,
  globalImagePrimary,
  cgPromptDraft,
  setCgPromptDraft,
  cgPromptUsedLlm,
  cgPromptWarning = null,
  cgDraftingPrompt,
  cgGenerating,
  savingDrawingCfg,
  extractingVisualDna = false,
  inlinePlanning = false,
  inlineRenderingAll = false,
  inlineIllustrationCount = 0,
  inlinePendingCount = 0,
  onDraftPrompt,
  onSaveConfig,
  onExtractVisualDna,
  onGenerateCg,
  onPlanInlineIllustrations,
  onRenderAllInlineIllustrations,
  onClose,
}) => {
  const effectiveProviderName = drawingDraft.provider || globalImagePrimary?.provider || "";
  const effectiveProviderInfo = compatibleDrawingProviders.find(
    (p) => p.name === effectiveProviderName,
  );
  const isManagedColabProvider = effectiveProviderName === MANAGED_COLAB_PROVIDER_ID;
  const isComfyProvider = isManagedColabProvider || effectiveProviderInfo?.apiType === "comfyui";

  const [comfyWorkflows, setComfyWorkflows] = useState<ComfyWorkflowSummary[]>([]);
  const [loadingWorkflows, setLoadingWorkflows] = useState(false);
  const [importOpen, setImportOpen] = useState(false);
  const [importName, setImportName] = useState("");
  const [importDesc, setImportDesc] = useState("");
  const [importRawJson, setImportRawJson] = useState("");
  const [importAutoMap, setImportAutoMap] = useState(true);
  const [importingWorkflow, setImportingWorkflow] = useState(false);
  const [workflowFeedback, setWorkflowFeedback] = useState<string | null>(null);
  const [probingComfy, setProbingComfy] = useState(false);
  const [probeResult, setProbeResult] = useState<ComfyProbeResult | null>(null);
  const [saveError, setSaveError] = useState<string | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const [chatu8Presets, setChatu8Presets] = useState<Chatu8PresetSummary[]>([]);
  const [importingChatu8, setImportingChatu8] = useState(false);
  const [chatu8Feedback, setChatu8Feedback] = useState<string | null>(null);
  const chatu8FileInputRef = useRef<HTMLInputElement | null>(null);
  const [dnaPanelOpen, setDnaPanelOpen] = useState(false);
  const [dnaRows, setDnaRows] = useState<Array<{ id: string; name: string; dna: string }>>([]);
  const [dnaFeedback, setDnaFeedback] = useState<string | null>(null);
  const dnaRowCounterRef = useRef(0);
  const dnaSyncSignatureRef = useRef("");

  const visualDnaMapSignature = JSON.stringify(
    Object.entries(drawingDraft.visualDnaMap ?? {}).sort(([a], [b]) => a.localeCompare(b)),
  );
  useEffect(() => {
    if (dnaSyncSignatureRef.current === visualDnaMapSignature) return;
    dnaSyncSignatureRef.current = visualDnaMapSignature;
    const entries = Object.entries(drawingDraft.visualDnaMap ?? {});
    setDnaRows(
      entries.map(([name, dna]) => ({
        id: `dna_${++dnaRowCounterRef.current}`,
        name,
        dna,
      })),
    );
  }, [visualDnaMapSignature, drawingDraft.visualDnaMap]);

  const commitDnaRowsToDraft = useCallback(
    (nextRows: Array<{ id: string; name: string; dna: string }>) => {
      setDnaRows(nextRows);
      const nextMap: Record<string, string> = {};
      for (const row of nextRows) {
        const k = row.name.trim();
        const v = row.dna.trim();
        if (k && v) nextMap[k] = v;
      }
      dnaSyncSignatureRef.current = JSON.stringify(
        Object.entries(nextMap).sort(([a], [b]) => a.localeCompare(b)),
      );
      setDrawingDraft((prev) => ({
        ...prev,
        visualDnaMap: nextMap,
      }));
    },
    [setDrawingDraft],
  );

  const refreshChatu8Presets = useCallback(async () => {
    try {
      const res = await theaterApi.listChatu8Presets();
      const list = Array.isArray(res?.presets) ? res.presets : [];
      setChatu8Presets(list);
      return list;
    } catch {
      return [];
    }
  }, []);

  useEffect(() => {
    void refreshChatu8Presets();
  }, [refreshChatu8Presets]);

  const handleImportChatu8File = async (file: File) => {
    if (importingChatu8) return;
    setImportingChatu8(true);
    setChatu8Feedback(null);
    try {
      const rawJson = await file.text();
      const res = await theaterApi.importChatu8Preset({ rawJson });
      await refreshChatu8Presets();
      setDrawingDraft((prev) => ({
        ...prev,
        chatu8PresetId: res.preset.id,
      }));
      setChatu8Feedback(
        `已导入「${res.preset.name}」（共 ${res.preset.totalEntries} 条：常驻 ${res.preset.alwaysEntries} / 关键词触发 ${res.preset.triggerEntries}）`,
      );
    } catch (err) {
      setChatu8Feedback(`导入 st-chatu8 预设失败：${String(err)}`);
    } finally {
      setImportingChatu8(false);
    }
  };

  const handleDeleteSelectedChatu8 = async () => {
    const id = drawingDraft.chatu8PresetId;
    if (!id) return;
    try {
      await theaterApi.deleteChatu8Preset(id);
      const list = await refreshChatu8Presets();
      setDrawingDraft((prev) => ({
        ...prev,
        chatu8PresetId: list[0]?.id ?? null,
      }));
      setChatu8Feedback("已删除该 st-chatu8 预设。");
    } catch (err) {
      setChatu8Feedback(`删除失败：${String(err)}`);
    }
  };

  const refreshComfyWorkflows = useCallback(async () => {
    setLoadingWorkflows(true);
    try {
      const res = await theaterApi.listComfyWorkflows();
      const list = Array.isArray(res?.workflows) ? res.workflows : [];
      setComfyWorkflows(list);
      return list;
    } catch (err) {
      setWorkflowFeedback(`读取工作流列表失败：${String(err)}`);
      return [];
    } finally {
      setLoadingWorkflows(false);
    }
  }, []);

  useEffect(() => {
    if (!isComfyProvider) return;
    setProbeResult(null);
    void refreshComfyWorkflows().then((list) => {
      setDrawingDraft((prev) => {
        const curId = prev.comfyWorkflowId || prev.model || "";
        if (isManagedColabProvider) {
          if (curId && (curId === MANAGED_COLAB_WORKFLOW_ID || list.some((w) => w.id === curId))) {
            return prev;
          }
          return {
            ...prev,
            comfyWorkflowId: MANAGED_COLAB_WORKFLOW_ID,
            model: MANAGED_COLAB_WORKFLOW_ID,
          };
        }
        if (list.length > 0) {
          if (curId && list.some((w) => w.id === curId)) return prev;
          return {
            ...prev,
            comfyWorkflowId: list[0].id,
            model: list[0].id,
          };
        }
        return prev;
      });
    });
  }, [isComfyProvider, isManagedColabProvider, effectiveProviderName, refreshComfyWorkflows, setDrawingDraft]);

  const handleUseManagedColabProvider = useCallback(() => {
    setDrawingDraft((prev) => ({
      ...prev,
      provider: MANAGED_COLAB_PROVIDER_ID,
      comfyWorkflowId: prev.comfyWorkflowId || MANAGED_COLAB_WORKFLOW_ID,
      model: prev.comfyWorkflowId || MANAGED_COLAB_WORKFLOW_ID,
      promptTemplate:
        !prev.promptTemplate || prev.promptTemplate === "natural_prose"
          ? "anima3_hybrid"
          : prev.promptTemplate,
      negativePrompt: prev.negativePrompt?.trim()
        ? prev.negativePrompt
        : DEFAULT_ANIME_NEGATIVE_PROMPT,
      size: prev.size === "1536x1024" ? "832x1216" : prev.size,
    }));
  }, [setDrawingDraft]);

  const handleProbeComfy = async () => {
    if (!effectiveProviderName || probingComfy) return;
    setProbingComfy(true);
    setProbeResult(null);
    try {
      const res = await theaterApi.probeComfyUi({ provider: effectiveProviderName });
      setProbeResult(res);
    } catch (err) {
      setProbeResult({
        ok: false,
        baseUrl: "",
        error: String(err),
      });
    } finally {
      setProbingComfy(false);
    }
  };

  const handleCreateAnima3Starter = async () => {
    if (importingWorkflow) return;
    setImportingWorkflow(true);
    setWorkflowFeedback(null);
    try {
      const res = await theaterApi.importComfyWorkflow({
        name: "Anima3 FP8 示例工作流",
        description: "UNETLoader + Qwen3 0.6B + Qwen-Image VAE 示例骨架（请按本地文件名微调或导入实导 API JSON）",
        starterTemplate: "anima3",
        autoMap: true,
      });
      await refreshComfyWorkflows();
      setDrawingDraft((prev) => ({
        ...prev,
        comfyWorkflowId: res.workflow.id,
        model: res.workflow.id,
        promptTemplate: prev.promptTemplate === "natural_prose" ? "anima3_hybrid" : prev.promptTemplate,
        negativePrompt: prev.negativePrompt?.trim()
          ? prev.negativePrompt
          : DEFAULT_ANIME_NEGATIVE_PROMPT,
        size: prev.size === "1536x1024" ? "832x1216" : prev.size,
      }));
      setWorkflowFeedback(
        `已创建「${res.workflow.name}」，并已切至 Anima3 混排提示词与常用负向词。`,
      );
    } catch (err) {
      setWorkflowFeedback(`创建示例失败：${String(err)}`);
    } finally {
      setImportingWorkflow(false);
    }
  };

  const handleImportWorkflowSubmit = async () => {
    if (importingWorkflow) return;
    const trimmedName = importName.trim();
    const trimmedJson = importRawJson.trim();
    if (!trimmedName || !trimmedJson) {
      setWorkflowFeedback("请填写工作流名称并粘贴/选择 ComfyUI API 格式 JSON。");
      return;
    }
    setImportingWorkflow(true);
    setWorkflowFeedback(null);
    try {
      const res = await theaterApi.importComfyWorkflow({
        name: trimmedName,
        description: importDesc.trim() || undefined,
        rawJson: trimmedJson,
        autoMap: importAutoMap,
      });
      await refreshComfyWorkflows();
      setDrawingDraft((prev) => ({
        ...prev,
        comfyWorkflowId: res.workflow.id,
        model: res.workflow.id,
      }));
      const m = res.autoMapSummary;
      const mappedNotes: string[] = [];
      if (m.alreadyTemplated) mappedNotes.push("保留原有占位符");
      else {
        if (m.mappedPositiveNode) mappedNotes.push(`正向=#${m.mappedPositiveNode}`);
        if (m.mappedNegativeNode) mappedNotes.push(`负向=#${m.mappedNegativeNode}`);
        if (m.mappedLatentNode) mappedNotes.push(`画幅=#${m.mappedLatentNode}`);
        if (m.mappedSeedNodes.length > 0) mappedNotes.push(`种子=${m.mappedSeedNodes.join(",")}`);
      }
      setWorkflowFeedback(
        `已导入「${res.workflow.name}」（${res.workflow.nodeCount} 个节点${mappedNotes.length ? ` · ${mappedNotes.join(" / ")}` : ""}）。`,
      );
      setImportOpen(false);
      setImportName("");
      setImportDesc("");
      setImportRawJson("");
    } catch (err) {
      setWorkflowFeedback(`导入失败：${String(err)}`);
    } finally {
      setImportingWorkflow(false);
    }
  };

  const handleDeleteSelectedWorkflow = async () => {
    const id = drawingDraft.comfyWorkflowId || drawingDraft.model;
    if (!id) return;
    try {
      await theaterApi.deleteComfyWorkflow(id);
      const list = await refreshComfyWorkflows();
      setDrawingDraft((prev) => ({
        ...prev,
        comfyWorkflowId: list[0]?.id ?? null,
        model: list[0]?.id ?? null,
      }));
      setWorkflowFeedback("已删除该 ComfyUI 工作流模板。");
    } catch (err) {
      setWorkflowFeedback(`删除失败：${String(err)}`);
    }
  };

  const selectedWorkflow = comfyWorkflows.find(
    (w) => w.id === (drawingDraft.comfyWorkflowId || drawingDraft.model),
  );
  const activePromptTemplate: TheaterDrawingPromptTemplate =
    drawingDraft.promptTemplate ?? "natural_prose";

  const runSaveConfig = async (silent: boolean): Promise<boolean> => {
    setSaveError(null);
    try {
      await onSaveConfig(silent);
      return true;
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setSaveError(`保存插画配置失败：${message}`);
      return false;
    }
  };

  return (
    <div
      onClick={() => {
        if (!cgGenerating) {
          theaterFoley.playClick("soft");
          onClose();
        }
      }}
      className="absolute inset-0 z-[60] flex items-center justify-center bg-[#231B16]/52 p-4"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="grimoire-floating-card theater-subpanel flex max-h-[90vh] w-full max-w-[740px] flex-col overflow-hidden rounded-[14px]"
      >
        <div className="flex items-center justify-between border-b border-[#D8C29B] bg-[#F4E9D6]/90 px-5 py-3">
          <div className="flex items-center gap-2.5 min-w-0">
            <span className="text-[#9E3B49] text-[13px]">✦</span>
            <span
              style={{ fontFamily: "var(--font-display)" }}
              className="text-[15.5px] font-semibold tracking-[0.04em] text-[#2F231A]"
            >
              本幕插画工坊
            </span>
            <span className="text-[12px] text-[#846D4E] truncate">
              CAPUT {displayedPageRoman} · 兼容 OpenAI / Gemini / Vertex AI / ComfyUI
            </span>
          </div>
          <button
            type="button"
            disabled={cgGenerating}
            onClick={() => {
              theaterFoley.playClick("soft");
              onClose();
            }}
            className="rounded-md px-2 py-0.5 text-[13px] text-[#7D6A50] hover:bg-[#EAE0CA]/70 hover:text-[#2F2418] disabled:opacity-40 cursor-pointer"
          >
            ✕
          </button>
        </div>

        <div className="flex-1 overflow-y-auto px-5 py-4 space-y-5 text-[12.5px] text-[#3B2E24]">
          {/* Section I: Provider & Model / ComfyUI Workflow */}
          <div className="space-y-3">
            <div className="grimoire-section-rule justify-between">
              <div className="flex items-center gap-2">
                <span>I</span>
                <span>绘图接口与模型（可覆盖全局魔力回路）</span>
              </div>
              <span className="text-[12px] font-normal text-[#7E684A]">
                {(() => {
                  const effProv = drawingDraft.provider || globalImagePrimary?.provider || "";
                  const effModel =
                    (isComfyProvider
                      ? selectedWorkflow?.name ||
                        (drawingDraft.comfyWorkflowId === MANAGED_COLAB_WORKFLOW_ID
                          ? "Colab 托管 Anima 工作流"
                          : drawingDraft.comfyWorkflowId)
                      : drawingDraft.model) ||
                    globalImagePrimary?.model ||
                    "";
                  const found = compatibleDrawingProviders.find((p) => p.name === effProv);
                  if (!effProv || !effModel) return "尚未指定生图模型或工作流";
                  const provDisplay =
                    effProv === MANAGED_COLAB_PROVIDER_ID ? "Colab 云端托管" : effProv;
                  return `${found?.protocolLabel ?? "自定义"} · ${provDisplay} / ${effModel}`;
                })()}
              </span>
            </div>

            <div className="grid grid-cols-2 gap-3">
              <div className="space-y-1.5">
                <label className="block text-[12px] font-medium text-[#725B3E]">绘图供应商</label>
                <Select
                  tone="auto"
                  size="sm"
                  aria-label="绘图供应商"
                  value={drawingDraft.provider ?? ""}
                  onChange={(val) => {
                    const nextProv = val || null;
                    if (nextProv === MANAGED_COLAB_PROVIDER_ID) {
                      handleUseManagedColabProvider();
                      return;
                    }
                    const match = compatibleDrawingProviders.find((p) => p.name === nextProv);
                    if (match?.apiType === "comfyui") {
                      const wfId = drawingDraft.comfyWorkflowId || comfyWorkflows[0]?.id || null;
                      setDrawingDraft((prev) => ({
                        ...prev,
                        provider: nextProv,
                        comfyWorkflowId: wfId,
                        model: wfId,
                      }));
                    } else {
                      const firstImageModel =
                        match?.models.find((m) => m.isImage)?.id ?? match?.models[0]?.id ?? null;
                      setDrawingDraft((prev) => ({
                        ...prev,
                        provider: nextProv,
                        model: nextProv ? firstImageModel : null,
                      }));
                    }
                  }}
                  options={[
                    {
                      value: "",
                      label: `跟随全局魔力回路${
                        globalImagePrimary?.provider && globalImagePrimary?.model
                          ? `（${globalImagePrimary.provider} · ${globalImagePrimary.model}）`
                          : "（未配置）"
                      }`,
                    },
                    ...compatibleDrawingProviders.map((p) => ({
                      value: p.name,
                      label:
                        p.name === MANAGED_COLAB_PROVIDER_ID
                          ? p.protocolLabel
                          : `${p.name} · ${p.protocolLabel}`,
                    })),
                  ]}
                />
              </div>

              <div className="space-y-1.5">
                <label className="block text-[12px] font-medium text-[#725B3E]">
                  {isComfyProvider
                    ? "ComfyUI 工作流模板（API 格式 JSON）"
                    : "生图模型（可下拉选择或直接填写模型 ID）"}
                </label>
                {isComfyProvider ? (
                  <div className="flex gap-1.5">
                    <Select
                      tone="auto"
                      size="sm"
                      aria-label="选择 ComfyUI 工作流"
                      value={drawingDraft.comfyWorkflowId || drawingDraft.model || ""}
                      onChange={(val) => {
                        const wfId = val || null;
                        setDrawingDraft((prev) => ({
                          ...prev,
                          comfyWorkflowId: wfId,
                          model: wfId,
                        }));
                      }}
                      className="flex-1"
                      options={[
                        {
                          value: "",
                          label: loadingWorkflows
                            ? "读取工作流中…"
                            : comfyWorkflows.length === 0
                              ? "尚未导入工作流（请点击下方导入）"
                              : "请选择一份工作流模板",
                        },
                        ...(isManagedColabProvider &&
                        !comfyWorkflows.some((w) => w.id === MANAGED_COLAB_WORKFLOW_ID)
                          ? [
                              {
                                value: MANAGED_COLAB_WORKFLOW_ID,
                                label: "✦ Colab 托管 Anima 工作流（自动匹配所选权重）",
                              },
                            ]
                          : []),
                        ...comfyWorkflows.map((wf) => ({
                          value: wf.id,
                          label: `${wf.name}（${wf.nodeCount} 节点）`,
                        })),
                      ]}
                    />
                    <GrimoireButton
                      variant="parchment"
                      size="xs"
                      disabled={probingComfy || !effectiveProviderName}
                      onClick={() => void handleProbeComfy()}
                    >
                      {probingComfy ? "探测中…" : "测试连接"}
                    </GrimoireButton>
                  </div>
                ) : drawingDraft.provider ? (
                  <div className="flex gap-1.5">
                    <input
                      type="text"
                      list="theater-drawing-model-list"
                      value={drawingDraft.model ?? ""}
                      onChange={(e) =>
                        setDrawingDraft((prev) => ({
                          ...prev,
                          model: e.target.value || null,
                        }))
                      }
                      placeholder="如 gemini-2.5-flash-image / imagen-3.0-generate-002 / gpt-image-1"
                      className="grimoire-ledger-input flex-1 !py-1.5 !text-[12.5px] font-mono"
                    />
                    <datalist id="theater-drawing-model-list">
                      {(
                        compatibleDrawingProviders.find((p) => p.name === drawingDraft.provider)
                          ?.models ?? []
                      ).map((m) => (
                        <option key={m.id} value={m.id}>
                          {m.isImage ? `${m.id}（推荐生图）` : m.id}
                        </option>
                      ))}
                    </datalist>
                  </div>
                ) : (
                  <div className="rounded-[7px] border border-[#DFCEA9] bg-[#F6EFE0]/80 px-3 py-2 text-[12px] text-[#6E5C45]">
                    {globalImagePrimary?.model
                      ? `全局模型：${globalImagePrimary.model}`
                      : "请在左侧选一个供应商，或前往「星相仪 → 魔力回路」添加 ComfyUI / 生图供应商"}
                  </div>
                )}
              </div>
            </div>

            {/* Managed Colab L4+ GPU Grabber & Instance Manager */}
            <TheaterColabGpuPanel
              isManagedSelected={isManagedColabProvider}
              onUseManagedProvider={handleUseManagedColabProvider}
              onWorkflowsMayHaveChanged={() => void refreshComfyWorkflows()}
            />

            {/* ComfyUI Workflow Toolbar & Importer */}
            {isComfyProvider && (
              <div className="rounded-[10px] border border-[#DFCEA9]/90 bg-[#FBF6EB]/75 px-3.5 py-3 space-y-2.5">
                <div className="flex flex-wrap items-center justify-between gap-2 text-[12px]">
                  <div className="flex flex-wrap items-center gap-2">
                    <GrimoireButton
                      variant="parchment"
                      size="xs"
                      onClick={() => {
                        setImportOpen((v) => !v);
                        setWorkflowFeedback(null);
                      }}
                    >
                      {importOpen ? "收起导入框" : "+ 导入 API 工作流 JSON"}
                    </GrimoireButton>
                    <GrimoireButton
                      variant="parchment"
                      size="xs"
                      disabled={importingWorkflow}
                      onClick={() => void handleCreateAnima3Starter()}
                    >
                      ✦ 创建 Anima3 示例模板
                    </GrimoireButton>
                    {selectedWorkflow && (
                      <button
                        type="button"
                        onClick={() => void handleDeleteSelectedWorkflow()}
                        className="text-[12px] text-[#9E3B49] hover:underline cursor-pointer px-1"
                      >
                        删除当前工作流
                      </button>
                    )}
                  </div>
                  {selectedWorkflow && (
                    <span className="text-[12px] text-[#7A6447] font-mono">
                      占位符：{selectedWorkflow.placeholders.join(" ") || "无"}
                    </span>
                  )}
                </div>

                {probeResult && (
                  <div
                    className={`rounded-md px-3 py-2 text-[12px] ${
                      probeResult.ok
                        ? "bg-[#E8F4EC] text-[#225C38] border border-[#A8D5B8]"
                        : "bg-[#FCECEB] text-[#8E2A2A] border border-[#E5B4B1]"
                    }`}
                  >
                    {probeResult.ok ? (
                      <>
                        ● 已连接 ComfyUI
                        {probeResult.comfyVersion ? ` v${probeResult.comfyVersion}` : ""}
                        {probeResult.deviceName ? ` · ${probeResult.deviceName}` : ""}
                        {probeResult.vramTotalMb
                          ? `（空闲显存 ${probeResult.vramFreeMb ?? "?"} / ${probeResult.vramTotalMb} MB）`
                          : ""}
                      </>
                    ) : (
                      <>▲ {probeResult.error || "连接失败"}</>
                    )}
                  </div>
                )}

                {workflowFeedback && (
                  <div className="text-[12px] text-[#5C4426]">{workflowFeedback}</div>
                )}

                {importOpen && (
                  <div className="space-y-2.5 border-t border-[#DFCEA9]/70 pt-2.5">
                    <div className="grid grid-cols-2 gap-2.5">
                      <input
                        type="text"
                        value={importName}
                        onChange={(e) => setImportName(e.target.value)}
                        placeholder="工作流名称（如 Anima3-FP8-竖图）"
                        className="grimoire-ledger-input !py-1.5 !text-[12.5px]"
                      />
                      <div className="flex items-center gap-2">
                        <input
                          ref={fileInputRef}
                          type="file"
                          accept=".json,application/json"
                          className="hidden"
                          onChange={(e) => {
                            const file = e.target.files?.[0];
                            if (!file) return;
                            if (!importName.trim()) {
                              setImportName(file.name.replace(/\.json$/i, ""));
                            }
                            void file.text().then((txt) => setImportRawJson(txt));
                            e.target.value = "";
                          }}
                        />
                        <GrimoireButton
                          variant="parchment"
                          size="xs"
                          onClick={() => fileInputRef.current?.click()}
                        >
                          选择 .json 文件
                        </GrimoireButton>
                        <label className="flex items-center gap-1.5 text-[12px] cursor-pointer select-none">
                          <GrimoireCheckbox
                            checked={importAutoMap}
                            onChange={setImportAutoMap}
                          />
                          <span>自动识别节点写占位符</span>
                        </label>
                      </div>
                    </div>
                    <textarea
                      rows={4}
                      value={importRawJson}
                      onChange={(e) => setImportRawJson(e.target.value)}
                      placeholder="粘贴 ComfyUI 导出的 Save (API Format) JSON（包含 class_type 节点）。支持占位符：%prompt%、%negative_prompt%、%width%、%height%、%seed%、%reference_image%"
                      className="grimoire-ledger-area w-full font-mono !text-[12px] resize-y"
                    />
                    <div className="flex justify-end gap-2">
                      <GrimoireButton
                        variant="parchment"
                        size="xs"
                        onClick={() => setImportOpen(false)}
                      >
                        取消
                      </GrimoireButton>
                      <GrimoireButton
                        variant="seal"
                        size="xs"
                        disabled={importingWorkflow}
                        onClick={() => void handleImportWorkflowSubmit()}
                      >
                        {importingWorkflow ? "导入中…" : "确认导入工作流"}
                      </GrimoireButton>
                    </div>
                  </div>
                )}
              </div>
            )}
          </div>

          {/* Section II: Resolution, Prompt Template, Style & Toggles */}
          <div className="space-y-3">
            <div className="grimoire-section-rule">
              <span>II</span>
              <span>画幅、提示词风格与自动化</span>
            </div>

            <div className="grid grid-cols-2 gap-3">
              <div className="space-y-1.5">
                <label className="block text-[12px] font-medium text-[#725B3E]">画面尺寸 / 比例</label>
                <Select
                  tone="auto"
                  size="sm"
                  aria-label="画面尺寸与比例"
                  value={drawingDraft.size ?? "1536x1024"}
                  onChange={(val) => setDrawingDraft((prev) => ({ ...prev, size: val }))}
                  options={[
                    ...(isComfyProvider
                      ? [
                          { value: "832x1216", label: "二次元竖幅 2:3（832×1216 · Anima3 推荐）" },
                          { value: "1216x832", label: "二次元横幅 3:2（1216×832 · 轻小说）" },
                          { value: "896x1152", label: "竖幅 7:9（896×1152）" },
                          { value: "1152x896", label: "横幅 9:7（1152×896）" },
                        ]
                      : []),
                    { value: "1536x1024", label: "横幅轻小说 3:2（1536×1024）" },
                    { value: "1792x1024", label: "宽银幕 16:9（1792×1024）" },
                    { value: "1024x1536", label: "竖幅立绘 2:3（1024×1536）" },
                    { value: "1024x1792", label: "长竖幅 9:16（1024×1792）" },
                    { value: "1024x1024", label: "方图 1:1（1024×1024）" },
                    { value: "auto", label: "由模型自动决定" },
                  ]}
                />
              </div>

              <div className="space-y-1.5">
                <label className="block text-[12px] font-medium text-[#725B3E]">
                  AI 提示词提炼模板（适配不同生图底模）
                </label>
                <Select
                  tone="auto"
                  size="sm"
                  aria-label="AI 提示词提炼模板"
                  value={activePromptTemplate}
                  onChange={(val) =>
                    setDrawingDraft((prev) => ({
                      ...prev,
                      promptTemplate: val as TheaterDrawingPromptTemplate,
                    }))
                  }
                  options={[
                    { value: "natural_prose", label: "自然语言（默认 · Gemini / GPT / Flux）" },
                    { value: "anima3_hybrid", label: "Anima3 V89 混排（全小写 · NL 前置 · 无质量/光影词）" },
                    { value: "moss_nl", label: "Moss V22 自然语言（结构标签 + 连贯英文画面句）" },
                    { value: "danbooru_tags", label: "Danbooru 纯标签（Illustrious / NoobAI）" },
                    { value: "custom", label: "自定义提炼指令" },
                  ]}
                />
              </div>
            </div>

            {activePromptTemplate === "custom" && (
              <div className="space-y-1.5">
                <label className="block text-[12px] font-medium text-[#725B3E]">
                  自定义画面提炼指令（告知 LLM 如何把剧情转成生图提示词）
                </label>
                <textarea
                  rows={2}
                  value={drawingDraft.customDistillPrompt ?? ""}
                  onChange={(e) =>
                    setDrawingDraft((prev) => ({
                      ...prev,
                      customDistillPrompt: e.target.value,
                    }))
                  }
                  placeholder="例如：输出英文 Danbooru 标签+简短场景句，始终保留角色发色与瞳色，不要输出任何中文解释。"
                  className="grimoire-ledger-area w-full !text-[12.5px] resize-y"
                />
              </div>
            )}

            <div className="grid grid-cols-2 gap-3">
              <div className="space-y-1.5">
                <label className="block text-[12px] font-medium text-[#725B3E]">
                  固定画风前缀（可选，叠加在提示词前）
                </label>
                <input
                  type="text"
                  value={drawingDraft.stylePrefix}
                  onChange={(e) =>
                    setDrawingDraft((prev) => ({ ...prev, stylePrefix: e.target.value }))
                  }
                  placeholder="如 masterpiece, best quality, anime light novel illustration"
                  className="grimoire-ledger-input w-full !py-1.5 !text-[12.5px]"
                />
              </div>

              {!isComfyProvider ? (
                <div className="space-y-1.5">
                  <label className="block text-[12px] font-medium text-[#725B3E]">
                    画质档位（OpenAI 接口生效）
                  </label>
                  <Select
                    tone="auto"
                    size="sm"
                    aria-label="画质档位"
                    value={drawingDraft.quality ?? "auto"}
                    onChange={(val) =>
                      setDrawingDraft((prev) => ({ ...prev, quality: val }))
                    }
                    options={[
                      { value: "auto", label: "自动（默认）" },
                      { value: "standard", label: "标准（standard）" },
                      { value: "hd", label: "高清（hd）" },
                      { value: "high", label: "高精细（high）" },
                      { value: "medium", label: "中等（medium）" },
                    ]}
                  />
                </div>
              ) : (
                <div className="space-y-1.5 flex flex-col justify-end">
                  <div className="rounded-[7px] border border-[#DFCEA9] bg-[#F6EFE0]/70 px-3 py-2 text-[12px] text-[#6E5C45]">
                    步数 / CFG / 采样器由 ComfyUI 工作流节点控制，种子每次自动随机。
                  </div>
                </div>
              )}
            </div>

            <div className="grid grid-cols-2 gap-x-4 gap-y-2 pt-1 text-[12.5px]">
              <label className="flex items-center gap-2 cursor-pointer select-none">
                <GrimoireCheckbox
                  checked={drawingDraft.useCardReference}
                  onChange={(checked) =>
                    setDrawingDraft((prev) => ({ ...prev, useCardReference: checked }))
                  }
                />
                <span title="外部角色卡将携带头像/立绘作参考（ComfyUI 需工作流含 %reference_image% 占位符）">
                  携带角色立绘参考
                </span>
              </label>
              <label className="flex items-center gap-2 cursor-pointer select-none">
                <GrimoireCheckbox
                  checked={drawingDraft.distillPromptWithLlm}
                  onChange={(checked) =>
                    setDrawingDraft((prev) => ({ ...prev, distillPromptWithLlm: checked }))
                  }
                />
                <span title="使用 LLM 按所选模板将本页正文提炼为纯净画面描述（自动剔除状态栏与思绪）">
                  AI 自动提炼画面
                </span>
              </label>
              <label className="flex items-center gap-2 cursor-pointer select-none">
                <GrimoireCheckbox
                  checked={drawingDraft.autoBackdrop}
                  onChange={(checked) =>
                    setDrawingDraft((prev) => ({ ...prev, autoBackdrop: checked }))
                  }
                />
                <span title="默认关闭以节省额度；开启后场景切换时在后台静默绘制空景背景">
                  转场自动绘背景
                </span>
              </label>
              <label className="flex items-center gap-2 cursor-pointer select-none">
                <GrimoireCheckbox
                  checked={Boolean(drawingDraft.autoCg)}
                  onChange={(checked) =>
                    setDrawingDraft((prev) => ({ ...prev, autoCg: checked }))
                  }
                />
                <span title="默认关闭；开启后每幕正文生成完毕将在后台自动提炼并绘制本幕插画（单并发防重复烧卡）">
                  每幕自动绘插画
                </span>
              </label>
              <label className="flex items-center gap-2 cursor-pointer select-none col-span-2">
                <GrimoireCheckbox
                  checked={drawingDraft.useVisualContinuity ?? true}
                  onChange={(checked) =>
                    setDrawingDraft((prev) => ({ ...prev, useVisualContinuity: checked }))
                  }
                />
                <span title="开启后自动将角色外观 DNA、命中世界书外貌、本幕 MVU 状态栏、记忆表册与上幕画面提示词注入单图提炼和 st-chatu8 多图规划">
                  人物一致性与剧情状态连贯（自动读取外观 DNA / 世界书 / MVU 状态栏 / 记忆表册 / 上幕服饰）
                </span>
              </label>
            </div>

            {/* Collapsible Character Visual DNA & Distillation Model Panel */}
            <div className="rounded-[10px] border border-[#DFCEA9]/90 bg-[#FBF6EB]/75 px-3.5 py-2.5 space-y-2.5">
              <div className="flex flex-wrap items-center justify-between gap-2 text-[12.5px]">
                <button
                  type="button"
                  onClick={() => setDnaPanelOpen((v) => !v)}
                  className="flex items-center gap-2 font-medium text-[#5C4426] hover:text-[#2F231A] cursor-pointer"
                >
                  <span>{dnaPanelOpen ? "▾" : "▸"}</span>
                  <span>角色外观 DNA 与画面提炼模型</span>
                  <span className="rounded border border-[#D8C29B] bg-[#F4E9D6]/85 px-2 py-0.5 text-[12px] font-normal text-[#7A5628]">
                    {Object.keys(drawingDraft.visualDnaMap ?? {}).length > 0
                      ? `已锚定 ${Object.keys(drawingDraft.visualDnaMap ?? {}).length} 位角色`
                      : "未提取（直读角色卡/世界书）"}
                  </span>
                </button>
                <div className="flex items-center gap-2">
                  {onExtractVisualDna && (
                    <GrimoireButton
                      variant="parchment"
                      size="xs"
                      disabled={extractingVisualDna || cgGenerating}
                      onClick={() => {
                        void (async () => {
                          setDnaFeedback(null);
                          const saved = await runSaveConfig(true);
                          if (!saved) return;
                          try {
                            await onExtractVisualDna();
                            setDnaPanelOpen(true);
                            setDnaFeedback(
                              "已提取角色固定外貌锚点（仅含发色/瞳色/体态等永久特征；服装与状态自动跟随剧情更新）。",
                            );
                          } catch (err) {
                            setDnaFeedback(`提取失败：${String(err)}`);
                          }
                        })();
                      }}
                      className="!text-[#7A2A34]"
                    >
                      {extractingVisualDna ? "提取中…" : "✦ AI 自动提取角色外观 DNA"}
                    </GrimoireButton>
                  )}
                  <button
                    type="button"
                    onClick={() => setDnaPanelOpen((v) => !v)}
                    className="text-[12px] text-[#7A6447] hover:underline cursor-pointer"
                  >
                    {dnaPanelOpen ? "收起" : "展开管理"}
                  </button>
                </div>
              </div>

              {dnaFeedback && <div className="text-[12px] text-[#5C4426]">{dnaFeedback}</div>}

              {dnaPanelOpen && (
                <div className="space-y-3 border-t border-[#DFCEA9]/70 pt-2.5">
                  {/* Optional Dedicated Distillation / st-chatu8 Planning Model */}
                  <div className="grid grid-cols-2 gap-3">
                    <div className="space-y-1.5">
                      <label className="block text-[12px] font-medium text-[#725B3E]">
                        提示词提炼 / 分镜规划供应商（可选省钱副模型）
                      </label>
                      <Select
                        tone="auto"
                        size="sm"
                        aria-label="提示词提炼供应商"
                        value={drawingDraft.distillProvider ?? ""}
                        onChange={(val) => {
                          const nextProv = val || null;
                          const matchedGroup = availableChatModelGroups.find(
                            (g) => g.provider === nextProv,
                          );
                          setDrawingDraft((prev) => ({
                            ...prev,
                            distillProvider: nextProv,
                            distillModel: nextProv ? matchedGroup?.models[0] ?? null : null,
                          }));
                        }}
                        options={[
                          {
                            value: "",
                            label: `自动（优先摘要副模型${
                              summaryModelHint ? `：${summaryModelHint}` : "，否则主对话模型"
                            }）`,
                          },
                          ...availableChatModelGroups.map((g) => ({
                            value: g.provider,
                            label: g.provider,
                          })),
                        ]}
                      />
                    </div>
                    <div className="space-y-1.5">
                      <label className="block text-[12px] font-medium text-[#725B3E]">
                        提炼 / 分镜模型 ID
                      </label>
                      {drawingDraft.distillProvider ? (
                        <>
                          <input
                            type="text"
                            list="theater-distill-model-list"
                            value={drawingDraft.distillModel ?? ""}
                            onChange={(e) =>
                              setDrawingDraft((prev) => ({
                                ...prev,
                                distillModel: e.target.value || null,
                              }))
                            }
                            placeholder="如 gemini-2.5-flash / deepseek-chat"
                            className="grimoire-ledger-input w-full !py-1.5 !text-[12px] font-mono"
                          />
                          <datalist id="theater-distill-model-list">
                            {(
                              availableChatModelGroups.find(
                                (g) => g.provider === drawingDraft.distillProvider,
                              )?.models ?? []
                            ).map((m) => (
                              <option key={m} value={m} />
                            ))}
                          </datalist>
                        </>
                      ) : (
                        <div className="rounded-[6px] border border-[#DFCEA9] bg-[#F6EFE0]/70 px-2.5 py-1.5 text-[12px] text-[#6E5C45]">
                          {summaryModelHint
                            ? `当前自动使用摘要副模型：${summaryModelHint}`
                            : "当前自动跟随主对话模型"}
                        </div>
                      )}
                    </div>
                  </div>

                  {/* Editable Character Visual DNA Rows */}
                  <div className="space-y-2">
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-[12px] text-[#7A6447]">
                        角色固定外观锚点（仅填发色、瞳色、体态、永久印记；勿写固定服装，以便随剧情换装）
                      </span>
                      <button
                        type="button"
                        onClick={() =>
                          setDnaRows((prev) => [
                            ...prev,
                            {
                              id: `dna_${++dnaRowCounterRef.current}`,
                              name: "",
                              dna: "",
                            },
                          ])
                        }
                        className="shrink-0 text-[12px] text-[#7A2A34] hover:underline cursor-pointer"
                      >
                        + 添加角色
                      </button>
                    </div>

                    {dnaRows.length === 0 ? (
                      <div className="rounded border border-dashed border-[#D8C29B] px-3 py-2.5 text-[12px] leading-relaxed text-[#846D4E]">
                        尚无固定外观锚点。点击右上角「✦ AI 自动提取角色外观 DNA」一键生成，或手动添加；st-chatu8 预设中的{" "}
                        <code className="font-mono">{"${角色名}$"}</code> 也会自动替换为此处的英文外观标签。
                      </div>
                    ) : (
                      <div className="space-y-2 max-h-[180px] overflow-y-auto pr-0.5">
                        {dnaRows.map((row) => (
                          <div
                            key={row.id}
                            className="grid grid-cols-[128px_1fr_26px] items-center gap-2"
                          >
                            <input
                              type="text"
                              value={row.name}
                              onChange={(e) => {
                                const next = dnaRows.map((r) =>
                                  r.id === row.id ? { ...r, name: e.target.value } : r,
                                );
                                commitDnaRowsToDraft(next);
                              }}
                              placeholder="角色名"
                              className="grimoire-ledger-input !py-1.5 !text-[12px]"
                            />
                            <input
                              type="text"
                              value={row.dna}
                              onChange={(e) => {
                                const next = dnaRows.map((r) =>
                                  r.id === row.id ? { ...r, dna: e.target.value } : r,
                                );
                                commitDnaRowsToDraft(next);
                              }}
                              placeholder="如 long ashen silver hair, violet eyes, slender witch"
                              className="grimoire-ledger-input !py-1.5 !text-[12px] font-mono"
                            />
                            <button
                              type="button"
                              title="删除该角色 DNA"
                              onClick={() => {
                                const next = dnaRows.filter((r) => r.id !== row.id);
                                commitDnaRowsToDraft(next);
                              }}
                              className="text-[12px] text-[#9E3B49] hover:text-[#6E1A1A] cursor-pointer text-center"
                            >
                              ✕
                            </button>
                          </div>
                        ))}
                      </div>
                    )}
                  </div>
                </div>
              )}
            </div>
          </div>

          {/* Section III: Positive & Negative Prompt */}
          <div className="space-y-3">
            <div className="grimoire-section-rule justify-between">
              <div className="flex items-center gap-2">
                <span>III</span>
                <span>本幕画面提示词</span>
                {cgPromptUsedLlm && (
                  <span className="rounded border border-[#C5A265]/55 bg-[#F7ECD7] px-2 py-0.5 text-[12px] font-normal text-[#7A5628]">
                    AI 已提炼
                  </span>
                )}
              </div>
              <div className="flex items-center gap-2">
                <GrimoireButton
                  variant="parchment"
                  size="xs"
                  disabled={cgDraftingPrompt || cgGenerating}
                  onClick={() =>
                    void onDraftPrompt(undefined, {
                      promptTemplate: activePromptTemplate,
                      stylePrefix: drawingDraft.stylePrefix,
                      customDistillPrompt: drawingDraft.customDistillPrompt,
                    })
                  }
                  className="!text-[#7A2A34]"
                >
                  {cgDraftingPrompt ? "提炼中…" : "✦ 重新提炼本幕画面"}
                </GrimoireButton>
              </div>
            </div>
            {cgPromptWarning && (
              <div className="flex items-start justify-between gap-2 rounded-[7px] border border-[#D8B46C] bg-[#FDF5E4] px-3 py-2 text-[12px] text-[#7A5216]">
                <span className="min-w-0 break-words">▲ {cgPromptWarning}</span>
                <button
                  type="button"
                  onClick={() => setDnaPanelOpen(true)}
                  className="shrink-0 font-medium text-[#7A2A34] hover:underline cursor-pointer"
                >
                  切换提炼模型
                </button>
              </div>
            )}
            <textarea
              rows={4}
              value={cgPromptDraft}
              onChange={(e) => setCgPromptDraft(e.target.value)}
              placeholder={
                cgDraftingPrompt
                  ? "正在根据本页正文与角色设定提炼纯净画面提示词……"
                  : "可在此直接微调画面主体、表情、动作、构图与光影；自动剔除状态栏文本"
              }
              className="grimoire-ledger-area w-full font-serif !text-[13px] !leading-[1.75] resize-y"
            />

            {isComfyProvider && (
              <div className="space-y-1.5">
                <div className="flex items-center justify-between gap-2">
                  <label className="text-[12px] font-medium text-[#725B3E]">
                    负向提示词（Negative Prompt · 注入 ComfyUI <code className="font-mono">%negative_prompt%</code>）
                  </label>
                  <button
                    type="button"
                    onClick={() =>
                      setDrawingDraft((prev) => ({
                        ...prev,
                        negativePrompt: DEFAULT_ANIME_NEGATIVE_PROMPT,
                      }))
                    }
                    className="shrink-0 text-[12px] text-[#7A2A34] hover:underline cursor-pointer"
                  >
                    填入二次元常用负向词
                  </button>
                </div>
                <textarea
                  rows={2}
                  aria-label="负向提示词"
                  value={drawingDraft.negativePrompt ?? ""}
                  onChange={(e) =>
                    setDrawingDraft((prev) => ({ ...prev, negativePrompt: e.target.value }))
                  }
                  placeholder="例如：lowres, bad anatomy, bad hands, worst quality, watermark..."
                  className="grimoire-ledger-area w-full font-mono !text-[12px] resize-y"
                />
              </div>
            )}

            <div className="text-[12px] leading-relaxed text-[#846D4E]">
              {isComfyProvider ? (
                <>
                  提示：本机跑 Anima3 建议使用 FP8/GGUF 量化权重并开启 ComfyUI 显存卸载；在 ComfyUI 中通过{" "}
                  <code className="font-mono">Save (API Format)</code> 导出工作流即可一键导入。
                </>
              ) : (
                <>
                  提示：Gemini 原生生图（如 <code className="font-mono">gemini-2.5-flash-image</code>
                  ）与 OpenAI <code className="font-mono">gpt-image-1</code>{" "}
                  支持携带立绘参考；若要连本地 ComfyUI，先在「星相仪 → 魔力回路」添加{" "}
                  <code className="font-mono">ComfyUI</code> 类型供应商即可。
                </>
              )}
            </div>
          </div>

          {/* Section IV: st-chatu8 Multi-Image Preset & Inline Paragraph Mounting */}
          <div className="space-y-3">
            <div className="grimoire-section-rule justify-between">
              <div className="flex items-center gap-2">
                <span>IV</span>
                <span>st-chatu8 多图预设（按段落内嵌多张插画）</span>
              </div>
              {inlineIllustrationCount > 0 && (
                <span className="text-[12px] font-normal text-[#7E684A]">
                  本幕已挂载 {inlineIllustrationCount} 张（待绘 {inlinePendingCount} 张）
                </span>
              )}
            </div>

            <div className="rounded-[10px] border border-[#DFCEA9]/90 bg-[#FBF6EB]/75 px-3.5 py-3 space-y-3">
              <div className="grid grid-cols-[1fr_104px] gap-3">
                <div className="space-y-1.5">
                  <label className="block text-[12px] font-medium text-[#725B3E]">
                    st-chatu8 预设（支持导入 V89 Anima3 / V22 Moss / Mosslayout JSON）
                  </label>
                  <Select
                    tone="auto"
                    size="sm"
                    aria-label="选择 st-chatu8 多图预设"
                    value={drawingDraft.chatu8PresetId ?? ""}
                    onChange={(val) =>
                      setDrawingDraft((prev) => ({
                        ...prev,
                        chatu8PresetId: val || null,
                      }))
                    }
                    options={[
                      { value: "", label: "不启用（单图模式）" },
                      ...chatu8Presets.map((p) => ({
                        value: p.id,
                        label: `${p.name}（${p.presetKind} · ${p.enabledEntries} 条）`,
                      })),
                    ]}
                  />
                </div>

                <div className="space-y-1.5">
                  <label className="block text-[12px] font-medium text-[#725B3E]">每幕张数</label>
                  <input
                    type="number"
                    min={1}
                    max={8}
                    value={drawingDraft.chatu8ImageCount ?? 3}
                    onChange={(e) => {
                      const n = Math.max(1, Math.min(8, Number(e.target.value) || 3));
                      setDrawingDraft((prev) => ({ ...prev, chatu8ImageCount: n }));
                    }}
                    className="grimoire-ledger-input w-full !py-1.5 !text-[12.5px] font-mono"
                  />
                </div>
              </div>

              <div className="flex flex-wrap items-center justify-between gap-2 text-[12px]">
                <div className="flex flex-wrap items-center gap-2">
                  <input
                    ref={chatu8FileInputRef}
                    type="file"
                    accept=".json,application/json"
                    className="hidden"
                    onChange={(e) => {
                      const f = e.target.files?.[0];
                      if (f) void handleImportChatu8File(f);
                      e.target.value = "";
                    }}
                  />
                  <GrimoireButton
                    variant="parchment"
                    size="xs"
                    disabled={importingChatu8}
                    onClick={() => chatu8FileInputRef.current?.click()}
                  >
                    {importingChatu8 ? "导入中…" : "+ 导入 st-chatu8 预设 JSON"}
                  </GrimoireButton>
                  {drawingDraft.chatu8PresetId && (
                    <button
                      type="button"
                      onClick={() => void handleDeleteSelectedChatu8()}
                      className="text-[12px] text-[#9E3B49] hover:underline cursor-pointer px-1"
                    >
                      删除当前预设
                    </button>
                  )}
                </div>

                <div className="flex flex-wrap items-center gap-2">
                  {onPlanInlineIllustrations && (
                    <GrimoireButton
                      variant="parchment"
                      size="xs"
                      disabled={!drawingDraft.chatu8PresetId || inlinePlanning || inlineRenderingAll}
                      onClick={() => {
                        void (async () => {
                          const saved = await runSaveConfig(true);
                          if (!saved) return;
                          await onPlanInlineIllustrations({
                            presetId: drawingDraft.chatu8PresetId ?? undefined,
                            imageCount: drawingDraft.chatu8ImageCount ?? 3,
                          });
                        })();
                      }}
                      className="!text-[#7A2A34]"
                    >
                      {inlinePlanning ? "分镜规划中…" : "✦ AI 规划本幕多图分镜"}
                    </GrimoireButton>
                  )}
                  {onRenderAllInlineIllustrations && inlinePendingCount > 0 && (
                    <GrimoireButton
                      variant="seal"
                      size="xs"
                      disabled={inlineRenderingAll || inlinePlanning}
                      onClick={() => {
                        void (async () => {
                          const saved = await runSaveConfig(true);
                          if (!saved) return;
                          await onRenderAllInlineIllustrations();
                        })();
                      }}
                    >
                      {inlineRenderingAll ? "逐张绘图中…" : `✦ 绘制全部待画 (${inlinePendingCount})`}
                    </GrimoireButton>
                  )}
                </div>
              </div>

              {chatu8Feedback && (
                <div className="text-[12px] text-[#5C4426]">{chatu8Feedback}</div>
              )}
              <div className="text-[12px] leading-relaxed text-[#846D4E]">
                选中预设后，开启「每幕自动绘插画」会自动按本预设规划并逐张嵌入正文对应段落；也可先只点「AI 规划本幕多图分镜」预览每段提示词，再单张点击「绘出此图」。
              </div>
            </div>
          </div>
        </div>

        {saveError && (
          <div className="flex items-center justify-between gap-2 border-t border-[#E5B4B1] bg-[#FCECEB] px-5 py-2.5 text-[12.5px] text-[#8E2A2A]">
            <span className="min-w-0 break-words">▲ {saveError}</span>
            <button
              type="button"
              onClick={() => setSaveError(null)}
              className="shrink-0 text-[12px] text-[#8E2A2A]/80 hover:text-[#6E1A1A] cursor-pointer"
            >
              ✕
            </button>
          </div>
        )}

        <div className="flex items-center justify-between gap-2 border-t border-[#D8C29B] bg-[#F4E9D6]/85 px-5 py-3">
          <GrimoireButton
            variant="parchment"
            size="sm"
            disabled={savingDrawingCfg || cgGenerating}
            onClick={() => void runSaveConfig(false)}
          >
            {savingDrawingCfg ? "保存中…" : "仅保存配置"}
          </GrimoireButton>
          <div className="flex items-center gap-2">
            <GrimoireButton
              variant="parchment"
              size="sm"
              disabled={cgGenerating}
              onClick={() => {
                theaterFoley.playClick("soft");
                onClose();
              }}
            >
              取消
            </GrimoireButton>
            <GrimoireButton
              variant="seal"
              size="md"
              disabled={cgGenerating || cgDraftingPrompt}
              onClick={() => {
                void (async () => {
                  const saved = await runSaveConfig(true);
                  if (!saved) return;
                  await onGenerateCg({
                    prompt: cgPromptDraft.trim() || undefined,
                    negativePrompt: isComfyProvider
                      ? (drawingDraft.negativePrompt ?? undefined)
                      : undefined,
                    force: true,
                    size: drawingDraft.size ?? undefined,
                    quality: drawingDraft.quality ?? undefined,
                    provider: drawingDraft.provider,
                    model: isComfyProvider
                      ? drawingDraft.comfyWorkflowId ||
                        drawingDraft.model ||
                        (isManagedColabProvider ? MANAGED_COLAB_WORKFLOW_ID : null)
                      : drawingDraft.model,
                    comfyWorkflowId: isComfyProvider
                      ? drawingDraft.comfyWorkflowId ||
                        (isManagedColabProvider ? MANAGED_COLAB_WORKFLOW_ID : null)
                      : null,
                    useCardReference: drawingDraft.useCardReference,
                  });
                })();
              }}
            >
              {cgGenerating
                ? "绘就中…"
                : hasExistingCg
                  ? "✦ 强制重绘本幕"
                  : "✦ 落笔绘就插画"}
            </GrimoireButton>
          </div>
        </div>
      </div>
    </div>
  );
};
