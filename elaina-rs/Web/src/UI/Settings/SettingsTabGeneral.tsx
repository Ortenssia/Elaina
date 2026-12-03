import { isComposingKey, isDismissKey } from "../../Service/companionKeys";
import { Select } from "../ui/select";
import React from "react";
import { TtsExportPanel } from "./TtsExportPanel";
import { ProviderApiField } from "./ProviderApiField";
import { providerApiInfo } from "../../Service/settings/providerApiTypes";
import { budgetErrors } from "../../Service/settings/budgetSettings";
import { SettingsBudgetPanel } from "./SettingsBudgetPanel";
import { ModelRouteSelect } from "./ModelRouteSelect";
import { VoiceRuntimeModeSettings } from "./VoiceRuntimeModeSettings";
import type { VoiceRuntimeModeSection } from "../../Service/settings/settingsSectionTypes";
import { isModelRouteEnabled, type ModelChoiceGroup } from "../../Service/settings/modelRoutePolicy";
import {
  INTERACTION_LANGUAGE_OPTIONS,
  isGptSovitsProvider,
  parseGptSovitsModel,
  joinGptSovitsModel,
  gptWeightOptions,
  sovitsWeightOptions,
  normalizeTtsProvider,
  normalizeMascotRenderScale,
  ttsProviderLookupKeys,
  ttsServiceIdForProvider,
  type RuntimeConfig,
  type MemoryConfig,
  type ModelRoute,
  type ProviderConfig,
  type CompanionConfig,
  type TtsActivationState,
  type TtsModelCatalogEntry,
  type TtsProviderMatrixEntry,
} from "../../Service/tts";
import { type useNavigationConfig, type CustomNavigationConfig } from "./useNavigationConfig";
import { LUMOS_ROLE_ROUTE_KEYS, type RouteKey, type SettingsTab } from "../../Service/settingsTypes";
import type {
  ProviderDescriptor,
  CapabilityDescriptor,
  ModelCatalogProvider,
  ModelCatalogSnapshot,
  ModelCatalogStatus,
} from "../../Service/commandBus";

interface SettingsTabGeneralProps {
  voiceRuntimeMode: VoiceRuntimeModeSection;
  ttsServiceBusy: boolean;
  tab: SettingsTab;
  runtimeConfig: RuntimeConfig | null;
  registeredProviders: ProviderDescriptor[];
  registeredCapabilities: CapabilityDescriptor[];
  catalog: ModelCatalogSnapshot | null;
  catalogLoading: boolean;
  syncingState: Record<string, boolean>;
  syncingAll: boolean;
  ttsProviderMatrix: TtsProviderMatrixEntry[];
  onUpdateRoute: (key: RouteKey, patch: Partial<ModelRoute>) => void;
  onRouteModelGroups: (key: RouteKey) => ModelChoiceGroup[];
  onRouteModelOptions: (key: RouteKey) => string[];
  onUpdateMemoryBudget: (patch: Partial<MemoryConfig>) => void;
  onUpdateAgentLimit: (limit: number) => void;
  onUpdateProvider: (name: string, patch: Partial<ProviderConfig>) => void;
  onAddProvider: () => void;
  onDeleteProvider: (name: string) => void;
  onRenameProvider: (oldName: string, newName: string) => void;
  onSyncProvider: (name: string) => void;
  onSyncAllProviders: () => void;
  onCommitManualModel: (provider: string, model: string) => void;
  catalogEntryFor: (provider: string) => ModelCatalogProvider | undefined;
  onUpdateCompanion: (patch: Partial<CompanionConfig>) => void;
  getTtsCatalogEntry: (provider: string) => import("../../Service/tts").TtsModelCatalogEntry | undefined;
  onActivateTtsProvider: (provider: string, model: string, language: string) => void;
  ttsActivationState: TtsActivationState | null;
  onTtsCatalogChange?: (entries: TtsModelCatalogEntry[]) => void;
  navigationProps: ReturnType<typeof useNavigationConfig>;
}

interface ProviderNameInputProps {
  name: string;
  onRename: (oldName: string, newName: string) => void;
}

const routeGroups: {
  id: "lumos" | "perception" | "image" | "voice";
  icon: string;
  eyebrow: string;
  title: string;
  subtitle: string;
  accent: string;
  borderClass: string;
  iconClass: string;
  eyebrowClass: string;
  cardAccentClass: string;
  routes: [RouteKey, string, string][];
}[] = [
  {
    id: "lumos",
    icon: "✦",
    eyebrow: "CORE REASONING",
    title: "Lumos 模型分工",
    subtitle: "按职能分配模型。未指定的职能跟随主推理核心，行为与以前相同。",
    accent: "from-[#3B6CC4]/24 via-[#263B63]/16 to-transparent",
    borderClass: "border-[#4F83E0]/32",
    iconClass: "border-[#5B8DEF]/40 bg-[#3B6CC4]/20 text-[#9EC2FF]",
    eyebrowClass: "text-[#8BB4F8]",
    cardAccentClass: "border-[#3B6CC4]/22 bg-[#151B28]",
    routes: [
      ["reason_primary", "Lumos 对话 · 主推理核心", "以伊蕾娜的身份回应日常交谈、主动问候，并结合工具结果回答。"],
      ["agent_primary", "行动", "判断是否需要工具并规划调用。指定后先由此模型规划，再由对话模型开口，每轮多一次请求。"],
      ["memory_primary", "记忆", "把日常对话整理成长期记忆、用户事实与共同经历，并做记忆维护。"],
      ["narrative_primary", "叙事", "撰写伊蕾娜自己的文字：旅行日记与不在一起时的旅途手记。"],
      ["reason_backup", "备用推理核心", "主模型失败或需要更稳妥输出时接管。"],
    ],
  },
  {
    id: "perception",
    icon: "◎",
    eyebrow: "PERCEPTION",
    title: "感知模型",
    subtitle: "把外部世界转成可被理解的上下文。",
    accent: "from-[#18A6B8]/22 via-[#154A59]/14 to-transparent",
    borderClass: "border-[#22B8CF]/30",
    iconClass: "border-[#22B8CF]/40 bg-[#18A6B8]/18 text-[#7BE3F2]",
    eyebrowClass: "text-[#67D5E8]",
    cardAccentClass: "border-[#22B8CF]/20 bg-[#141E27]",
    routes: [
      ["vision_primary", "视觉观测", "桌面、相机和图片理解使用的多模态模型。"],
      ["asr_primary", "语音听写", "把你的声音转写成可进入对话的文本。"],
    ],
  },
  {
    id: "image",
    icon: "✎",
    eyebrow: "ILLUSTRATION",
    title: "绘图模型",
    subtitle: "在对话中请伊蕾娜作画，作品会保存到旅途世界。",
    accent: "from-[#D96B91]/20 via-[#5E2840]/14 to-transparent",
    borderClass: "border-[#E57399]/28",
    iconClass: "border-[#E57399]/35 bg-[#D96B91]/18 text-[#F8B4CB]",
    eyebrowClass: "text-[#F09BB8]",
    cardAccentClass: "border-[#E57399]/20 bg-[#1E1721]",
    routes: [["image_primary", "图片生成", "选择支持通用图片生成接口的模型，也可以不启用。"]],
  },
  {
    id: "voice",
    icon: "♪",
    eyebrow: "VOICE SYNTHESIS",
    title: "语音合成",
    subtitle: "决定 Elaina 用哪一种声音回应你。",
    accent: "from-[#D8A24A]/22 via-[#5A421C]/14 to-transparent",
    borderClass: "border-[#E6B05C]/32",
    iconClass: "border-[#E6B05C]/40 bg-[#D8A24A]/18 text-[#FAD696]",
    eyebrowClass: "text-[#F0C77B]",
    cardAccentClass: "border-[#E6B05C]/22 bg-[#1D1B17]",
    routes: [["tts_primary", "语音合成", "把日语或双语文本炼成角色语音。"]],
  },
];

/** Latency and cost are attributes of a role, shown next to it. */
const ROLE_TRAITS: Partial<Record<RouteKey, { label: string; live: boolean; hint: string }>> = {
  reason_primary: { label: "在线 · 影响回复速度", live: true, hint: "每次回复都会等待这个模型。" },
  agent_primary: { label: "在线 · 影响回复速度", live: true, hint: "需要工具的回合会先等待它完成规划。" },
  memory_primary: { label: "后台 · 可选经济模型", live: false, hint: "在回复之后运行，不影响回复速度；需要稳定输出 JSON。" },
  narrative_primary: { label: "后台 · 看重文笔", live: false, hint: "在启动整理或写日记时运行，不影响回复速度。" },
};

const modelInputClass =
  "min-w-0 w-full px-3 py-2 rounded-lg bg-[var(--elaina-bg-deep)]/60 border border-[var(--elaina-border-glass)] text-[var(--elaina-text-main)] text-xs focus:outline-none focus:ring-1 focus:ring-[var(--elaina-gold)]/50";

const routeStatusLabel = (route?: ModelRoute) => {
  if (!route?.provider || !route?.model) return "未配置";
  return "已配置";
};

const routeStatusClass = (route?: ModelRoute) => {
  if (!route?.provider || !route?.model) return "border-rose-300/25 bg-rose-400/10 text-rose-200";
  return "border-emerald-300/25 bg-emerald-400/10 text-emerald-200";
};

const TERMINAL_ACTIVATION_PHASES = new Set(["ready", "failed"]);

// ── Model catalog presentation helpers ──────────────────────────────

const CATALOG_STATUS_LABEL: Record<ModelCatalogStatus, string> = {
  never: "未同步",
  ok: "已同步",
  stale: "同步失败·保留上次",
  error: "同步失败",
};

const catalogStatusClass = (status: ModelCatalogStatus) => {
  if (status === "ok") return "border-emerald-300/25 bg-emerald-400/10 text-emerald-200";
  if (status === "stale") return "border-amber-300/25 bg-amber-400/10 text-amber-200";
  if (status === "error") return "border-rose-300/25 bg-rose-400/10 text-rose-200";
  return "border-[var(--elaina-border-glass)] bg-white/5 text-[var(--elaina-text-muted)]";
};

const formatSyncTime = (iso?: string | null) => {
  if (!iso) return "从未同步";
  const parsed = new Date(iso);
  if (Number.isNaN(parsed.getTime())) return "从未同步";
  const now = Date.now();
  const minutes = Math.floor((now - parsed.getTime()) / 60000);
  if (minutes < 1) return "刚刚同步";
  if (minutes < 60) return `${minutes} 分钟前同步`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours} 小时前同步`;
  return `${Math.floor(hours / 24)} 天前同步`;
};

const activationPhaseLabel = (phase?: string) => {
  switch (phase) {
    case "validating": return "正在校验设置";
    case "stopping_previous": return "正在释放旧引擎";
    case "starting": return "正在启动服务";
    case "loading_model": return "正在加载模型";
    case "probing": return "正在验证语音";
    case "rolling_back": return "启动失败，正在恢复旧引擎";
    case "ready": return "已通过语音验证";
    case "failed": return "启动或验证失败";
    default: return "启动并应用";
  }
};

const recommendedCatalogModel = (entry?: TtsModelCatalogEntry) => {
  if (entry?.type === "style-bert") {
    return entry.models.find((model) => model !== "default") ?? entry.models[0] ?? "default";
  }
  if (entry?.type === "gpt-sovits" && entry.default_or_recommended_pair) {
    return joinGptSovitsModel(
      entry.default_or_recommended_pair[0],
      entry.default_or_recommended_pair[1],
    );
  }
  return "default";
};

interface ActivationFeedbackProps {
  state: TtsActivationState | null;
  provider: string;
}

const ActivationFeedback: React.FC<ActivationFeedbackProps> = ({ state, provider }) => {
  if (!state || normalizeTtsProvider(state.target_provider) !== normalizeTtsProvider(provider)) {
    return null;
  }
  const failed = state.phase === "failed";
  return (
    <div className={`col-span-full rounded-lg border px-3 py-2 text-[10px] leading-relaxed ${
      failed
        ? "border-rose-300/30 bg-rose-400/10 text-rose-100"
        : "border-cyan-300/25 bg-cyan-400/10 text-cyan-100"
    }`}>
      <div className="font-bold">{activationPhaseLabel(state.phase)}</div>
      {state.error_message && <div className="mt-1 break-words opacity-90">{state.error_message}</div>}
      {failed && state.previous_provider && (
        <div className="mt-1 opacity-75">活动引擎仍为 {state.previous_provider}</div>
      )}
    </div>
  );
};

const ProviderNameInput: React.FC<ProviderNameInputProps> = ({ name, onRename }) => {
  const [val, setVal] = React.useState(name);
  const cancelled = React.useRef(false);
  
  React.useEffect(() => {
    setVal(name);
  }, [name]);
  
  const handleBlur = () => {
    if (cancelled.current) { cancelled.current = false; return; }
    if (val.trim() && val !== name) {
      onRename(name, val.trim());
    } else {
      setVal(name);
    }
  };
  
  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (isComposingKey(e.nativeEvent)) return;
    if (e.key === "Enter" && !e.repeat) {
      (e.target as HTMLInputElement).blur();
    } else if (isDismissKey(e.nativeEvent)) {
      e.preventDefault();
      e.stopPropagation();
      cancelled.current = true;
      setVal(name);
      (e.target as HTMLInputElement).blur();
    }
  };
  
  return (
    <input
      name={`provider_name_${name}`}
      value={val}
      onChange={(e) => setVal(e.target.value)}
      onBlur={handleBlur}
      onKeyDown={handleKeyDown}
      className="min-w-0 font-bold text-[var(--elaina-text-main)] px-2 py-1 rounded-md bg-[var(--elaina-bg-deep)]/60 border border-[var(--elaina-border-glass)] focus:outline-none focus:ring-1 focus:ring-[var(--elaina-gold)]/50"
    />
  );
};

const ManualModelEntry: React.FC<{ provider: string; onCommit: (provider: string, model: string) => void }> = ({ provider, onCommit }) => {
  const [model, setModel] = React.useState("");
  return (
    <details className="mt-2 text-xs">
      <summary className="cursor-pointer text-[var(--elaina-text-muted)]">手动添加模型</summary>
      <div className="mt-2 flex gap-2">
        <input aria-label={`${provider} 手动模型 ID`} value={model} onChange={(event) => setModel(event.target.value)}
          className={modelInputClass} placeholder="输入接口支持的模型 ID" />
        <button type="button" disabled={!model.trim()} onClick={() => onCommit(provider, model.trim())}
          className="shrink-0 rounded border border-[var(--elaina-gold)]/30 px-3 text-[var(--elaina-gold)] disabled:opacity-40">添加到列表</button>
      </div>
    </details>
  );
};

interface RouteCardProps {
  routeKey: RouteKey;
  label: string;
  description: string;
  route: ModelRoute;
  modelGroups: ModelChoiceGroup[];
  modelOptions: string[];
  syncing: boolean;
  onSync: () => void;
  onUpdateRoute: (key: RouteKey, patch: Partial<ModelRoute>) => void;
  runtimeConfig: RuntimeConfig | null;
  ttsProviderMatrix: TtsProviderMatrixEntry[];
  onActivateTtsProvider: (provider: string, model: string, language: string) => void;
  ttsActivationState?: TtsActivationState | null;
  voiceLanguage?: string;
  onVoiceLanguageChange?: (language: string) => void;
  isActiveTtsRoute?: boolean;
  ttsCatalogEntry?: TtsModelCatalogEntry;
  onTtsCatalogChange?: (entries: TtsModelCatalogEntry[]) => void;
  cardAccentClass?: string;
  isPrimaryHero?: boolean;
}

const LANGUAGE_LABELS: Record<string, string> = {
  zh: "中文",
  en: "英语",
  ja: "日语",
};

const RouteCard: React.FC<RouteCardProps> = ({
  routeKey,
  label,
  description,
  route,
  modelGroups,
  modelOptions,
  syncing,
  onSync,
  onUpdateRoute,
  runtimeConfig,
  ttsProviderMatrix,
  onActivateTtsProvider,
  ttsActivationState = null,
  voiceLanguage,
  onVoiceLanguageChange,
  isActiveTtsRoute = false,
  ttsCatalogEntry,
  onTtsCatalogChange,
  cardAccentClass = "border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/25",
  isPrimaryHero = false,
}) => {
  const activationBusy = Boolean(
    ttsActivationState && !TERMINAL_ACTIVATION_PHASES.has(ttsActivationState.phase),
  );
  const providerCap = ttsProviderMatrix.find(
    (entry) => normalizeTtsProvider(entry.capability.id) === normalizeTtsProvider(route.provider)
  )?.capability;
  const isGptSovits = routeKey === "tts_primary" && isGptSovitsProvider(route.provider);
  const weights = isGptSovits ? parseGptSovitsModel(route.model) : null;
  const gptCatalog = ttsCatalogEntry?.type === "gpt-sovits" ? ttsCatalogEntry : undefined;
  const gptOpts = !weights ? [] : gptCatalog ? [...gptCatalog.gpt_weights] : gptWeightOptions(modelOptions);
  const sovitsOpts = !weights ? [] : gptCatalog ? [...gptCatalog.sovits_weights] : sovitsWeightOptions(modelOptions);
  const styleCatalog = !isGptSovits && ttsCatalogEntry?.type === "style-bert" ? ttsCatalogEntry : undefined;
  const weightAvailable = routeKey !== "tts_primary" || Boolean(styleCatalog?.models.includes(route.model));
  const followsChat = (LUMOS_ROLE_ROUTE_KEYS as readonly string[]).includes(routeKey);
  const optional = followsChat || routeKey === "vision_primary" || routeKey === "asr_primary" || routeKey === "image_primary";
  const roleTrait = ROLE_TRAITS[routeKey];
  const modelSelect = (
    <ModelRouteSelect
      name={`${routeKey}_model`}
      route={route}
      groups={modelGroups}
      optional={optional}
      {...(followsChat ? {
        emptyLabel: "跟随主推理核心",
        emptyHint: "未指定：使用主推理核心。选择模型即可让此职能单独使用它。",
      } : {})}
      localWeights={routeKey === "tts_primary"}
      disabled={activationBusy}
      className={modelInputClass}
      onChange={(selection) => {
        onUpdateRoute(routeKey, selection);
        if (routeKey === "tts_primary" && selection.provider !== route.provider && runtimeConfig) {
          const rememberedLanguage = ttsProviderLookupKeys(selection.provider)
            .map((key) => runtimeConfig.companion.tts_provider_language_preferences?.[key])
            .find(Boolean);
          const cap = ttsProviderMatrix.find(
            (entry) => normalizeTtsProvider(entry.capability.id) === normalizeTtsProvider(selection.provider)
          )?.capability;
          onVoiceLanguageChange?.(rememberedLanguage || cap?.default_language || "ja");
        }
      }}
    />
  );
  const statusBadge = (
    <span className={`flex-shrink-0 rounded-full border px-2 py-0.5 text-[10px] font-bold ${
      routeKey === "tts_primary" && isActiveTtsRoute
        ? "border-emerald-300/25 bg-emerald-400/10 text-emerald-200"
        : optional && !isModelRouteEnabled(route)
        ? "border-[var(--elaina-border-glass)] bg-white/5 text-[var(--elaina-text-muted)]"
        : routeStatusClass(route)
    }`}>
      {routeKey === "tts_primary" ? (isActiveTtsRoute ? "当前引擎" : "待启用") : (optional && !isModelRouteEnabled(route) ? (followsChat ? "跟随主模型" : "未启用") : routeStatusLabel(route))}
    </span>
  );

  const cardShellClass = isPrimaryHero
    ? "rounded-xl border border-[#5B8DEF]/50 border-l-[3px] border-l-[#5B8DEF] bg-[#1A2438] p-4 shadow-[0_8px_24px_rgba(32,68,142,0.18)]"
    : routeKey === "tts_primary"
    ? "rounded-xl border border-[#E6B05C]/30 border-l-[3px] border-l-[#E6B05C] bg-[#1D1B17] p-3.5"
    : `rounded-xl border ${cardAccentClass} p-3.5`;

  return (
    <article className={cardShellClass}>
      <div className="mb-2.5 flex items-start justify-between gap-3">
        <div className="min-w-0">
          {isGptSovits ? (
            <div className="text-sm font-bold text-[var(--elaina-text-main)]">{label}</div>
          ) : (
            <div className="flex flex-wrap items-center gap-1.5">
              {isPrimaryHero && (
                <span className="rounded-md bg-[#3B6CC4]/25 border border-[#5B8DEF]/45 px-1.5 py-px text-[9px] font-bold tracking-wider text-[#A8C9FF]">
                  核心主脑
                </span>
              )}
              <span className={isPrimaryHero ? "text-[15px] font-bold text-[#F0F5FF]" : "text-sm font-bold text-[var(--elaina-text-main)]"}>{label}</span>
              {roleTrait && <span className={`rounded-full border px-1.5 py-px text-[9px] font-bold ${roleTrait.live
                ? "border-amber-300/30 bg-amber-300/10 text-amber-200"
                : "border-sky-300/25 bg-sky-300/10 text-sky-200"}`} title={roleTrait.hint}>{roleTrait.label}</span>}
            </div>
          )}
          <div className="mt-0.5 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">{description}</div>
        </div>
        {isGptSovits ? statusBadge : (
          <div className="flex flex-shrink-0 items-center gap-1.5">
            {routeKey !== "tts_primary" && (
              <button
                onClick={onSync}
                disabled={syncing}
                title="刷新所有提供商的模型选项"
                className="rounded-full border border-[var(--elaina-gold)]/35 bg-[var(--elaina-gold)]/10 px-2 py-0.5 text-[10px] font-bold text-[var(--elaina-gold)] transition-colors hover:bg-[var(--elaina-gold)]/20 disabled:cursor-not-allowed disabled:opacity-45"
              >
                {syncing ? "刷新中" : "刷新模型"}
              </button>
            )}
            {statusBadge}
          </div>
        )}
      </div>
      {isGptSovits && <div className="mb-2.5">{modelSelect}</div>}
      <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
        {!isGptSovits && modelSelect}
        {weights ? (
          <>
            {ttsCatalogEntry && ttsCatalogEntry.type === "gpt-sovits" && ttsCatalogEntry.missing_folders.length > 0 && (
              <div className="col-span-full rounded border border-rose-300/30 bg-rose-400/10 px-2.5 py-1.5 text-[10px] text-rose-200">
                <strong>未找到以下权重目录：</strong>
                <ul className="list-inside list-disc mt-0.5">
                  {ttsCatalogEntry.missing_folders.map((folder) => (
                    <li key={folder}>{folder}</li>
                  ))}
                </ul>
              </div>
            )}
            {(gptOpts.length === 0 || sovitsOpts.length === 0) && ttsCatalogEntry?.type === "gpt-sovits" && ttsCatalogEntry.missing_folders.length === 0 && (
              <div className="col-span-full rounded border border-amber-300/30 bg-amber-400/10 px-2.5 py-1.5 text-[10px] text-amber-200">
                没有在这个目录中找到任何支持格式的模型文件 (.ckpt, .pth)。
              </div>
            )}
            <label className="min-w-0">
              <span className="mb-1 block text-[10px] font-bold tracking-[0.12em] text-[var(--elaina-gold)]/80">
                GPT 权重
              </span>
              <Select
                name={`${routeKey}_gpt_weight`}
                value={weights.gptWeight}
                disabled={activationBusy}
                placeholder="请选择 GPT 权重"
                onChange={(gptWeight) =>
                  onUpdateRoute(routeKey, {
                    model: joinGptSovitsModel(
                      gptWeight,
                      weights.sovitsWeight === "default"
                        ? (sovitsOpts[0] ?? "default")
                        : weights.sovitsWeight,
                    ),
                  })
                }
                className={modelInputClass}
                options={gptOpts.map((g) => ({ value: g, label: g }))}
              />
            </label>
            <label className="min-w-0">
              <span className="mb-1 block text-[10px] font-bold tracking-[0.12em] text-[var(--elaina-gold)]/80">
                SoVITS 权重
              </span>
              <Select
                name={`${routeKey}_sovits_weight`}
                value={weights.sovitsWeight}
                disabled={activationBusy}
                placeholder="请选择 SoVITS 权重"
                onChange={(sovitsWeight) =>
                  onUpdateRoute(routeKey, {
                    model: joinGptSovitsModel(
                      weights.gptWeight === "default"
                        ? (gptOpts[0] ?? "default")
                        : weights.gptWeight,
                      sovitsWeight,
                    ),
                  })
                }
                className={modelInputClass}
                options={sovitsOpts.map((s) => ({ value: s, label: s }))}
              />
            </label>
          </>
        ) : (
          <>
            {routeKey === "tts_primary" && <label className="col-span-full block min-w-0">
              <span className="mb-1 block text-[10px] font-bold text-[var(--elaina-gold)]/80">模型权重{styleCatalog?.runtime ? ` · ${styleCatalog.runtime === "onnx" ? "ONNX" : styleCatalog.runtime === "torch" ? "PyTorch" : "不可用"}` : ""}</span>
              <Select name={`${routeKey}_weight`} value={route.model} disabled={activationBusy} className={modelInputClass} placeholder="请选择权重"
                onChange={(model) => onUpdateRoute(routeKey, { model })}
                options={[
                  ...(!weightAvailable && route.model ? [{ value: route.model, label: `${route.model}（当前后端不可用）`, disabled: true }] : []),
                  ...(styleCatalog?.models ?? []).map((model) => ({ value: model, label: model })),
                  ...(styleCatalog?.unavailable_models ?? []).filter((model) => model !== route.model)
                    .map((model) => ({ value: model, label: `${model}（尚未导出 ONNX）`, disabled: true })),
                ]} />
              {!weightAvailable && <span className="mt-1 block text-[10px] text-amber-200">{styleCatalog?.unavailable_reason || "请先选择当前后端可用的权重，再启动并应用。"}</span>}
              {styleCatalog?.runtime === "onnx" && Boolean(styleCatalog.unavailable_models?.length) && <span className="mt-1 block text-[10px] text-[var(--elaina-text-muted)]">灰色权重尚未导出为 ONNX，当前后端无法加载。</span>}
            </label>}
            {styleCatalog && <TtsExportPanel catalog={styleCatalog} selectedModel={route.model} onCatalogChange={onTtsCatalogChange} />}
          </>
        )}
        {routeKey === "tts_primary" && providerCap && (
          <label className="col-span-full min-w-0 mt-1 block">
            <span className="mb-1 block text-[10px] font-bold tracking-[0.12em] text-[var(--elaina-gold)]/80">
              语音语言
            </span>
            <Select
              name={`${routeKey}_voice_language`}
              value={isGptSovits ? voiceLanguage! : voiceLanguage || runtimeConfig?.companion.tts_speech_language || "ja"}
              disabled={activationBusy}
              onChange={(language) => onVoiceLanguageChange?.(language)}
              className={modelInputClass}
              options={providerCap.normal_ui_languages.map((lang) => ({ value: lang, label: LANGUAGE_LABELS[lang] || lang }))}
            />
          </label>
        )}
        {routeKey === "tts_primary" && (
          <>
          <ActivationFeedback state={ttsActivationState} provider={route.provider} />
          <div className="col-span-full flex justify-end mt-2">
            <button
              onClick={() => onActivateTtsProvider(route.provider, route.model, isGptSovits ? voiceLanguage! : voiceLanguage || "ja")}
              disabled={activationBusy || (weights ? weights.gptWeight === "default" || weights.sovitsWeight === "default" : !weightAvailable || !route.model)}
              className={`px-4 py-1.5 rounded border text-xs font-bold transition-colors disabled:cursor-not-allowed disabled:opacity-55 ${
                activationBusy
                  ? "animate-pulse border-cyan-300/35 bg-cyan-400/15 text-cyan-100 motion-reduce:animate-none"
                  : "bg-[var(--elaina-gold)]/20 text-[var(--elaina-gold)] border-[var(--elaina-gold)]/40 hover:bg-[var(--elaina-gold)]/30"
              }`}
            >
              {activationBusy ? activationPhaseLabel(ttsActivationState?.phase) : (isActiveTtsRoute ? "重新验证" : "启动并应用")}
            </button>
          </div>
          </>
        )}
      </div>
    </article>
  );
};

export const SettingsTabGeneral: React.FC<SettingsTabGeneralProps> = ({
  voiceRuntimeMode,
  ttsServiceBusy,
  tab: settingsTab,
  runtimeConfig,
  registeredProviders,
  registeredCapabilities,
  catalogLoading,
  syncingState,
  syncingAll,
  ttsProviderMatrix,
  onUpdateRoute,
  onRouteModelGroups,
  onRouteModelOptions,
  onUpdateMemoryBudget,
  onUpdateAgentLimit,
  onUpdateProvider,
  onAddProvider,
  onDeleteProvider,
  onRenameProvider,
  onSyncProvider,
  onSyncAllProviders,
  onCommitManualModel,
  catalogEntryFor,
  onUpdateCompanion,
  getTtsCatalogEntry,
  onActivateTtsProvider,
  ttsActivationState,
  navigationProps,
  onTtsCatalogChange,
}) => {
  const [preferenceView, setPreferenceView] = React.useState<"budgets" | "interaction" | "window">("budgets");
  const [ttsDraft, setTtsDraft] = React.useState<ModelRoute>({
    provider: runtimeConfig?.tts_primary.provider ?? "Style-Bert-VITS2-JPEXTRA",
    model: runtimeConfig?.tts_primary.model ?? "default",
  });
  const [ttsDraftLanguage, setTtsDraftLanguage] = React.useState(
    runtimeConfig?.companion.tts_speech_language || "ja",
  );

  const catalogProviders: Record<string, ModelCatalogProvider> = Object.fromEntries(Object.keys(runtimeConfig?.providers ?? {})
    .flatMap((name) => { const entry = catalogEntryFor(name); return entry ? [[name, entry]] : []; }));
  const configuredProviderNames = Object.keys(runtimeConfig?.providers ?? {});
  const syncedProviderCount = configuredProviderNames.filter(
    (name) => catalogProviders[name]?.status === "ok",
  ).length;
  const catalogModelCount = Object.values(catalogProviders).reduce(
    (total, entry) => total + (entry?.models?.length ?? 0),
    0,
  );
  const latestSyncValues = Object.values(catalogProviders)
    .map((entry) => entry?.fetched_at)
    .filter((value): value is string => Boolean(value))
    .sort();
  const latestSync = latestSyncValues.length > 0
    ? latestSyncValues[latestSyncValues.length - 1]
    : undefined;

  React.useEffect(() => {
    if (!runtimeConfig) return;
    setTtsDraft(runtimeConfig.tts_primary);
    setTtsDraftLanguage(runtimeConfig.companion.tts_speech_language || "ja");
  }, [
    runtimeConfig?.tts_primary.provider,
    runtimeConfig?.tts_primary.model,
    runtimeConfig?.companion.tts_speech_language,
  ]);

  const updateTtsDraft = (_key: RouteKey, patch: Partial<ModelRoute>) => {
    setTtsDraft((current) => {
      const provider = patch.provider ?? current.provider;
      const providerChanged =
        normalizeTtsProvider(provider) !== normalizeTtsProvider(current.provider);
      return {
        provider,
        model: patch.model
          ?? (providerChanged ? recommendedCatalogModel(getTtsCatalogEntry(provider)) : current.model),
      };
    });
  };

  const jumpToSection = (sectionId: string) => {
    document.getElementById(sectionId)?.scrollIntoView({ behavior: "smooth", block: "start" });
  };

  const providerHealthBorder = (status: ModelCatalogStatus) => {
    if (status === "ok") return "border-l-emerald-400/80";
    if (status === "stale") return "border-l-amber-400/80";
    if (status === "error") return "border-l-rose-400/80";
    return "border-l-slate-500/60";
  };

  if (settingsTab !== "models" && settingsTab !== "preferences") {
    return null;
  }

  return (
    <>
      {settingsTab === "models" && (
        <div className="flex flex-col gap-5 text-xs mb-6">
          {/* ── Top Active Circuit Overview + Quick Navigation ── */}
          {runtimeConfig && (
            <div className="flex flex-col gap-3">
              <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
                <button
                  type="button"
                  onClick={() => jumpToSection("models-group-lumos")}
                  className="group relative overflow-hidden rounded-xl border border-[#5B8DEF]/35 bg-[#182133] px-3.5 py-3 text-left transition-all hover:border-[#5B8DEF]/65"
                >
                  <div className="absolute inset-x-0 top-0 h-[3px] bg-gradient-to-r from-[#5B8DEF] to-[#3B6CC4]" />
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[10px] font-bold tracking-[0.14em] text-[#8BB4F8]">✦ 主推理</span>
                    <span className="rounded-full bg-[#3B6CC4]/20 px-1.5 py-px text-[9px] font-bold text-[#A8C9FF]">核心</span>
                  </div>
                  <div className="mt-1 truncate text-sm font-bold text-[#F0F5FF]">
                    {runtimeConfig.reason_primary.provider || "未选择"}
                  </div>
                  <div className="mt-0.5 truncate text-[10.5px] text-[#9BB0CE]">
                    {runtimeConfig.reason_primary.model || "未配置模型"}
                  </div>
                </button>

                <button
                  type="button"
                  onClick={() => jumpToSection("models-group-perception")}
                  className="group relative overflow-hidden rounded-xl border border-[#22B8CF]/30 bg-[#14222C] px-3.5 py-3 text-left transition-all hover:border-[#22B8CF]/60"
                >
                  <div className="absolute inset-x-0 top-0 h-[3px] bg-gradient-to-r from-[#22B8CF] to-[#0EA5E9]" />
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[10px] font-bold tracking-[0.14em] text-[#67D5E8]">◎ 感知</span>
                    <span className="rounded-full bg-[#22B8CF]/15 px-1.5 py-px text-[9px] font-bold text-[#8CE9F7]">视觉 · 听写</span>
                  </div>
                  <div className="mt-1 truncate text-sm font-bold text-[#E8F8FC]">
                    {isModelRouteEnabled(runtimeConfig.vision_primary) ? runtimeConfig.vision_primary.model : "视觉未启用"}
                  </div>
                  <div className="mt-0.5 truncate text-[10.5px] text-[#8BB3C2]">
                    {isModelRouteEnabled(runtimeConfig.asr_primary) ? runtimeConfig.asr_primary.model : "听写未启用"}
                  </div>
                </button>

                <button
                  type="button"
                  onClick={() => jumpToSection("models-group-voice")}
                  className="group relative overflow-hidden rounded-xl border border-[#E6B05C]/35 bg-[#221E17] px-3.5 py-3 text-left transition-all hover:border-[#E6B05C]/65"
                >
                  <div className="absolute inset-x-0 top-0 h-[3px] bg-gradient-to-r from-[#E6B05C] to-[#D98E32]" />
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[10px] font-bold tracking-[0.14em] text-[#F0C77B]">♪ 语音</span>
                    <span className="rounded-full bg-[#E6B05C]/18 px-1.5 py-px text-[9px] font-bold text-[#FAD99E]">TTS</span>
                  </div>
                  <div className="mt-1 truncate text-sm font-bold text-[#FDF6E9]">
                    {runtimeConfig.tts_primary.provider || "未选择"}
                  </div>
                  <div className="mt-0.5 truncate text-[10.5px] text-[#C5B496]">
                    {runtimeConfig.tts_primary.model || "未配置模型"}
                  </div>
                </button>
              </div>

              <div className="flex flex-wrap items-center gap-1.5 px-0.5">
                <span className="text-[10px] font-bold tracking-wider text-[var(--elaina-text-muted)] mr-1">快速定位：</span>
                <button type="button" onClick={() => jumpToSection("models-group-lumos")} className="rounded-full border border-[#5B8DEF]/30 bg-[#3B6CC4]/12 px-2.5 py-1 text-[10.5px] font-bold text-[#9EC2FF] hover:bg-[#3B6CC4]/24 transition-colors">
                  ✦ 核心与分工
                </button>
                <button type="button" onClick={() => jumpToSection("models-group-perception")} className="rounded-full border border-[#22B8CF]/30 bg-[#18A6B8]/12 px-2.5 py-1 text-[10.5px] font-bold text-[#7BE3F2] hover:bg-[#18A6B8]/24 transition-colors">
                  ◎ 感知模型
                </button>
                <button type="button" onClick={() => jumpToSection("models-group-image")} className="rounded-full border border-[#E57399]/30 bg-[#D96B91]/12 px-2.5 py-1 text-[10.5px] font-bold text-[#F5ADC5] hover:bg-[#D96B91]/24 transition-colors">
                  ✎ 绘图模型
                </button>
                <button type="button" onClick={() => jumpToSection("models-group-voice")} className="rounded-full border border-[#E6B05C]/30 bg-[#D8A24A]/12 px-2.5 py-1 text-[10.5px] font-bold text-[#FAD696] hover:bg-[#D8A24A]/24 transition-colors">
                  ♪ 语音合成
                </button>
                <button type="button" onClick={() => jumpToSection("models-section-providers")} className="rounded-full border border-emerald-400/30 bg-emerald-500/10 px-2.5 py-1 text-[10.5px] font-bold text-emerald-300 hover:bg-emerald-500/20 transition-colors">
                  ⌘ 接口与密钥 ({configuredProviderNames.length})
                </button>
              </div>
            </div>
          )}

          {/* ── Primary Zone: Model Routing & Role Assignment ── */}
          <div className="flex flex-col gap-3.5">
            {runtimeConfig ? (
              <>
                <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[#4F83E0]/30 border-l-[3px] border-l-[#5B8DEF] bg-[#182030] px-4 py-3">
                  <div className="min-w-0">
                    <div className="text-[9.5px] font-bold uppercase tracking-[0.18em] text-[#8BB4F8]">MODEL ROUTING</div>
                    <h3 className="m-0 mt-0.5 text-[16px] font-bold leading-snug tracking-wide text-[#F0F5FF]">模型用途与路由</h3>
                    <div className="mt-0.5 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">
                      {catalogLoading
                        ? "正在读取模型目录…"
                        : `${syncedProviderCount}/${configuredProviderNames.length} 个提供商已同步 · 共 ${catalogModelCount} 个模型 · ${formatSyncTime(latestSync)}`}
                    </div>
                  </div>
                  <button
                    onClick={onSyncAllProviders}
                    disabled={syncingAll || Object.values(syncingState).some(Boolean) || configuredProviderNames.length === 0}
                    title="按当前填写的连接配置刷新全部模型列表"
                    className="rounded-lg border border-[#5B8DEF]/45 bg-[#3B6CC4]/20 px-3.5 py-1.5 text-[11px] font-bold text-[#B3D0FF] transition-colors hover:bg-[#3B6CC4]/35 disabled:cursor-not-allowed disabled:opacity-45"
                  >
                    {syncingAll ? "刷新中…" : "↻ 刷新全部模型"}
                  </button>
                </div>

                {routeGroups.map((group) => {
                  const renderRouteCard = ([key, label, description]: [RouteKey, string, string]) => {
                    const route = key === "tts_primary" ? ttsDraft : (runtimeConfig[key] ?? { provider: "", model: "" });
                    const catalogEntry = key === "tts_primary"
                      ? getTtsCatalogEntry(route.provider)
                      : undefined;
                    const modelOptions = catalogEntry?.type === "style-bert"
                      ? catalogEntry.models
                      : onRouteModelOptions(key);
                    const isActiveTtsRoute = key === "tts_primary"
                      && normalizeTtsProvider(route.provider) === normalizeTtsProvider(runtimeConfig.tts_primary.provider)
                      && route.model === runtimeConfig.tts_primary.model
                      && ttsDraftLanguage === (runtimeConfig.companion.tts_speech_language || "ja");
                    return (
                      <RouteCard
                        key={key}
                        routeKey={key}
                        label={label}
                        description={description}
                        route={route}
                        modelGroups={onRouteModelGroups(key)}
                        modelOptions={modelOptions}
                        ttsCatalogEntry={catalogEntry}
                        onTtsCatalogChange={onTtsCatalogChange}
                        syncing={syncingAll || Object.values(syncingState).some(Boolean)}
                        onSync={onSyncAllProviders}
                        onUpdateRoute={key === "tts_primary" ? updateTtsDraft : onUpdateRoute}
                        runtimeConfig={runtimeConfig}
                        ttsProviderMatrix={ttsProviderMatrix}
                        onActivateTtsProvider={onActivateTtsProvider}
                        ttsActivationState={key === "tts_primary" ? ttsActivationState : null}
                        voiceLanguage={key === "tts_primary" ? ttsDraftLanguage : undefined}
                        onVoiceLanguageChange={key === "tts_primary" ? setTtsDraftLanguage : undefined}
                        isActiveTtsRoute={isActiveTtsRoute}
                        cardAccentClass={group.cardAccentClass}
                        isPrimaryHero={key === "reason_primary"}
                      />
                    );
                  };

                  const primaryLumos = group.id === "lumos" ? group.routes.filter(([k]) => k === "reason_primary") : [];
                  const secondaryLumos = group.id === "lumos" ? group.routes.filter(([k]) => k !== "reason_primary") : [];

                  return (
                    <section
                      id={`models-group-${group.id}`}
                      key={group.title}
                      className={`overflow-hidden rounded-2xl border ${group.borderClass} bg-[#131823]`}
                    >
                      <div className={`border-b border-white/[0.06] bg-gradient-to-r ${group.accent} px-4 py-3 flex items-center gap-3`}>
                        <span className={`flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border text-xs font-bold ${group.iconClass}`}>
                          {group.icon}
                        </span>
                        <div className="min-w-0">
                          <div className="flex items-center gap-2">
                            <span className="text-[13px] font-bold text-[#F0F4FC]">{group.title}</span>
                            <span className={`text-[9px] font-bold uppercase tracking-[0.16em] ${group.eyebrowClass}`}>
                              {group.eyebrow}
                            </span>
                          </div>
                          <div className="mt-0.5 text-[10.5px] leading-relaxed text-[var(--elaina-text-muted)]">{group.subtitle}</div>
                        </div>
                      </div>

                      <div className="flex flex-col gap-3 p-3.5">
                        {group.id === "lumos" ? (
                          <>
                            {primaryLumos.map(renderRouteCard)}
                            <div className="flex items-center gap-2 pt-0.5">
                              <span className="text-[10px] font-bold tracking-[0.12em] text-[#8C9AB2]">可选职能分流</span>
                              <span className="h-px flex-1 bg-white/[0.07]" />
                              <span className="text-[10px] text-[var(--elaina-text-muted)]">未指定时自动跟随主推理核心</span>
                            </div>
                            <div className="grid grid-cols-1 lg:grid-cols-2 gap-2.5">
                              {secondaryLumos.map(renderRouteCard)}
                            </div>
                          </>
                        ) : group.id === "perception" ? (
                          <div className="grid grid-cols-1 lg:grid-cols-2 gap-2.5">
                            {group.routes.map(renderRouteCard)}
                          </div>
                        ) : (
                          group.routes.map(renderRouteCard)
                        )}
                        {group.routes.some(([key]) => key === "tts_primary")
                          && (normalizeTtsProvider(ttsDraft.provider) === "Style-Bert-VITS2-JPEXTRA" || isGptSovitsProvider(ttsDraft.provider))
                          && <VoiceRuntimeModeSettings settings={voiceRuntimeMode} serviceBusy={ttsServiceBusy}
                            service={ttsServiceIdForProvider(ttsDraft.provider)} />}
                      </div>
                    </section>
                  );
                })}
              </>
            ) : (
              <div className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/20 px-4 py-8 text-center text-[var(--elaina-text-muted)] text-xs">
                还没有载入运行时配置。
              </div>
            )}
          </div>

          {/* ── Infrastructure Zone: API Providers & Keys ── */}
          <div id="models-section-providers" className="flex flex-col gap-3.5 pt-2 border-t border-white/[0.08] text-sm">
            <div className="flex flex-wrap justify-between items-center gap-2 rounded-xl border border-emerald-400/25 border-l-[3px] border-l-emerald-400 bg-[#142022] px-4 py-3">
              <div>
                <div className="text-[9.5px] font-bold uppercase tracking-[0.18em] text-emerald-300/90">API PROVIDERS</div>
                <h3 className="m-0 mt-0.5 text-[16px] font-bold leading-snug tracking-wide text-[#EEF9F5]">连接与模型列表</h3>
                <div className="mt-0.5 text-[10px] text-[var(--elaina-text-muted)]">修改后自动保存。刷新使用当前地址和密钥，下一次对话会使用已保存的连接。</div>
              </div>
              <button
                onClick={onAddProvider}
                disabled={!runtimeConfig}
                className="px-3.5 py-1.5 text-xs font-bold text-[#0D211B] bg-emerald-400 hover:bg-emerald-300 disabled:opacity-40 rounded-lg transition-all"
              >
                + 添加提供商 ↗
              </button>
            </div>

            {runtimeConfig &&
              Object.entries(runtimeConfig.providers).map(([name, provider]) => {
                const entry = catalogEntryFor(name);
                const status: ModelCatalogStatus = entry?.status ?? "never";
                return (
                <div
                  key={name}
                  className={`rounded-xl border border-[#2B364A] border-l-[3px] ${providerHealthBorder(status)} bg-[#161C28] p-3.5`}
                >
                  <div className="mb-2.5 flex items-start justify-between gap-3">
                    <div className="flex min-w-0 flex-col gap-1">
                      <ProviderNameInput name={name} onRename={onRenameProvider} />
                      <span className="text-[10px] text-[var(--elaina-text-muted)] truncate">
                        {entry
                          ? `${entry.models.length} 个模型 · ${formatSyncTime(entry.fetched_at)}`
                          : "尚未同步模型列表"}
                      </span>
                    </div>
                    <div className="flex flex-shrink-0 flex-col items-end gap-1">
                      <span className={`rounded-full border px-2 py-0.5 text-[10px] font-bold ${catalogStatusClass(status)}`}>
                        {CATALOG_STATUS_LABEL[status]}
                      </span>
                      <span className="rounded-full border border-sky-300/25 bg-sky-400/10 px-2 py-0.5 text-[10px] font-bold text-sky-200">
                        {providerApiInfo(provider.api_type).label}
                      </span>
                    </div>
                  </div>

                  <ProviderApiField value={provider.api_type} onChange={(api_type) => onUpdateProvider(name, { api_type })} />
                  <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                    <label className="min-w-0">
                      <span className="mb-1 block text-[10px] font-bold tracking-[0.12em] text-emerald-300/85">
                        接口地址
                      </span>
                      <input
                        value={provider.base_url}
                        onChange={(e) => onUpdateProvider(name, { base_url: e.target.value })}
                        className={modelInputClass}
                        placeholder="例如 https://api.deepseek.com 或 http://127.0.0.1:1234/v1"
                        title="接口地址 Base URL；接口类型改变后请核对地址"
                      />
                    </label>
                    <label className="min-w-0">
                      <span className="mb-1 block text-[10px] font-bold tracking-[0.12em] text-emerald-300/85">
                        密钥
                      </span>
                      <input
                        type="password"
                        autoComplete="off"
                        value={provider.api_key}
                        onChange={(e) => onUpdateProvider(name, { api_key: e.target.value })}
                        className={modelInputClass}
                        placeholder="例如 sk-...；本地服务可填 lm-studio"
                        title="API Key；本地服务可填占位值"
                      />
                    </label>
                  </div>

                  <div className="mt-2.5 flex gap-2">
                    <button
                      onClick={() => onSyncProvider(name)}
                      disabled={syncingAll || Boolean(syncingState[name]) || !provider.base_url.trim()}
                      title="按当前地址和密钥刷新；仅同一来源失败时保留上次结果"
                      className="px-3 py-1.5 text-[10px] font-bold text-white bg-[#3B6CC4] hover:bg-[#4A7CD4] disabled:opacity-50 rounded-lg transition-all"
                    >
                      {syncingState[name] ? "刷新中..." : "刷新模型列表"}
                    </button>
                    <button
                      onClick={() => onDeleteProvider(name)}
                      className="px-3 py-1.5 text-[10px] font-bold text-red-300 border border-red-500/30 bg-red-950/20 hover:bg-red-900/30 rounded-lg transition-all"
                    >
                      删除提供商
                    </button>
                  </div>
                  <div className="mt-2 text-[10px] text-[var(--elaina-text-muted)] break-all">
                    {entry?.endpoint ? `模型来源：${entry.endpoint}/models` : "当前连接尚未刷新模型列表；旧接口的列表不会用于当前连接。"}
                  </div>
                  <ManualModelEntry provider={name} onCommit={onCommitManualModel} />
                  {entry && entry.models.length > 0 && (
                    <details className="mt-2 text-xs">
                      <summary className="cursor-pointer text-[var(--elaina-gold)]">查看 {entry.models.length} 个模型</summary>
                      <div className="mt-2 max-h-48 overflow-y-auto flex flex-wrap gap-1.5">
                        {entry.models.map((model) => (
                          <span key={model.id} className="rounded bg-white/5 px-2 py-1 break-all">
                            {model.id}{model.source === "manual" ? " · 手动" : ""}
                          </span>
                        ))}
                      </div>
                    </details>
                  )}
                  {entry?.last_error && status !== "ok" && (
                    <div className="mt-2 rounded-lg border border-amber-300/25 bg-amber-400/10 px-3 py-2 text-[10px] leading-relaxed text-amber-100">
                      上次同步失败：{entry.last_error}
                      {entry.models.length > 0 && `（仍保留 ${entry.models.length} 个模型）`}
                    </div>
                  )}
                </div>
              );
            })}
            <div className="rounded-lg border border-[var(--elaina-border-glass)]/60 bg-[#141A26] px-3 py-2 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">
              Base URL 是兼容 OpenAI 的接口根地址；API Key 是对应服务密钥。输出上限、等待时间和采样温度统一在「星仪调律 → 对话与资源预算」调整。
            </div>

            <details className="text-xs text-[var(--elaina-text-muted)]">
              <summary className="cursor-pointer">高级：启动时加载的提供商与能力</summary>
            {registeredCapabilities.length > 0 && (
              <div className="mt-3 border-t border-[var(--elaina-border-glass)] pt-3">
                <div className="text-[var(--elaina-text-main)] text-xs font-bold mb-2">系统能力 (Capabilities)</div>
                <div className="flex flex-wrap gap-1.5">
                  {registeredCapabilities.map((cap) => (
                    <span
                      key={cap.id}
                      className="px-2 py-0.5 rounded-md bg-sky-500/15 border border-sky-500/25 text-sky-200 text-[10px] font-mono"
                      title={cap.description}
                    >
                      {cap.name || cap.id} ({cap.kind})
                    </span>
                  ))}
                </div>
              </div>
            )}

            {registeredProviders.length > 0 && (
              <div className="mt-3 border-t border-[var(--elaina-border-glass)] pt-3">
                <div className="text-[var(--elaina-text-main)] text-xs font-bold mb-2">已加载插件与提供商</div>
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                  {registeredProviders.map((prov) => (
                    <div
                      key={prov.id}
                      className="p-2 rounded-lg border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/20 flex flex-col gap-0.5 text-xs"
                    >
                      <div className="flex justify-between items-center gap-2">
                        <span className="text-[var(--elaina-text-main)] font-bold font-mono truncate">{prov.name}</span>
                        <span className="flex-shrink-0 px-1.5 py-0.5 rounded bg-blue-500/20 text-blue-200 text-[9px] uppercase font-mono tracking-wider">
                          {prov.kind}
                        </span>
                      </div>
                      <span className="text-[var(--elaina-text-muted)] text-[10px] leading-snug">{prov.description}</span>
                    </div>
                  ))}
                </div>
              </div>
            )}
            </details>
          </div>
        </div>
      )}

      {settingsTab === "preferences" && runtimeConfig && (
        <div className="flex flex-col gap-3 text-xs">
          <div className="grid grid-cols-3 gap-2" role="group" aria-label="星仪调律分区">
            {([
              ["budgets", "对话预算"], ["interaction", "语言与回应"], ["window", "窗口与界面"],
            ] as const).map(([view, label]) => (
              <button key={view} type="button" aria-pressed={preferenceView === view}
                onClick={() => setPreferenceView(view)}
                className={`rounded-xl border px-3 py-2.5 text-xs font-bold transition-colors ${preferenceView === view
                  ? "border-[var(--elaina-gold)]/50 bg-[var(--elaina-gold)]/10 text-[var(--elaina-gold)]"
                  : "border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/25 text-[var(--elaina-text-muted)] hover:bg-white/5"}`}>
                {label}
              </button>
            ))}
          </div>
          {preferenceView !== "budgets" && budgetErrors(runtimeConfig).length > 0 && (
            <button type="button" onClick={() => setPreferenceView("budgets")}
              className="rounded-xl border border-rose-400/30 bg-rose-950/25 p-3 text-left text-rose-200">
              预算设置有误，点击返回修正后将自动保存。
            </button>
          )}
          {preferenceView === "budgets" && <SettingsBudgetPanel config={runtimeConfig} onUpdateMemory={onUpdateMemoryBudget}
            onUpdateProvider={onUpdateProvider} onUpdateAgentLimit={onUpdateAgentLimit} />}
          {preferenceView === "interaction" && <>
          <div className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/25 p-3.5 flex flex-col gap-3">
            <div className="text-xs font-bold text-[var(--elaina-text-main)] border-b border-[var(--elaina-border-glass)] pb-2">输入与回应</div>
            <div className="grid grid-cols-[minmax(80px,auto)_1fr] gap-2.5 items-center">
              <div className="text-[var(--elaina-text-muted)]">麦克风模式</div>
              <Select value={runtimeConfig.companion.mic_mode} onChange={(mic_mode) => onUpdateCompanion({ mic_mode })} className={modelInputClass}
                options={[{ value: "quick", label: "快捷输入" }, { value: "push_to_talk", label: "按住说话" }, { value: "continuous", label: "持续聆听" }]} />
              <div className="text-[var(--elaina-text-muted)]">显示模式</div>
              <Select
                value={runtimeConfig.companion.response_display_mode || "instant"}
                onChange={(response_display_mode) => onUpdateCompanion({ response_display_mode })}
                className={modelInputClass}
                options={[{ value: "instant", label: "立刻显示气泡" }, { value: "voice_sync", label: "语音开始时显示气泡" }]}
              />
              <div className="text-[var(--elaina-text-muted)]">交互语言</div>
              <Select value={runtimeConfig.companion.interaction_language} onChange={(interaction_language) => onUpdateCompanion({ interaction_language })} className={modelInputClass} title="控制气泡优先显示中文、日语或中日双语"
                options={INTERACTION_LANGUAGE_OPTIONS.map((option) => ({ value: option.value, label: option.label }))} />
            </div>
          </div>

          <div className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/25 p-3.5 flex flex-col gap-3">
            <div className="text-xs font-bold text-[var(--elaina-text-main)] border-b border-[var(--elaina-border-glass)] pb-2">显示与 TTS 语言</div>
            <div className="grid grid-cols-[minmax(90px,auto)_1fr] gap-2.5 items-center">
              <div className="text-[var(--elaina-text-muted)]">气泡主语言</div>
              <Select
                value={runtimeConfig.companion.display_primary_language || "zh"}
                onChange={(display_primary_language) => onUpdateCompanion({ display_primary_language })}
                className={modelInputClass}
                title="气泡中主要显示的语言"
                options={[{ value: "zh", label: "中文" }, { value: "ja", label: "日本語" }, { value: "en", label: "English" }]}
              />
              <div className="text-[var(--elaina-text-muted)]">字幕开关</div>
              <label className="flex items-center gap-2 px-3 py-2 rounded-lg bg-[var(--elaina-bg-deep)]/60 border border-[var(--elaina-border-glass)]">
                <input
                  type="checkbox"
                  checked={runtimeConfig.companion.display_subtitle_enabled ?? true}
                  onChange={(e) => onUpdateCompanion({ display_subtitle_enabled: e.target.checked })}
                />
                <span>显示第二语言字幕</span>
              </label>
              <div className="text-[var(--elaina-text-muted)]">字幕语言</div>
              <Select
                value={runtimeConfig.companion.display_subtitle_language || "ja"}
                onChange={(display_subtitle_language) => onUpdateCompanion({ display_subtitle_language })}
                className={modelInputClass}
                disabled={!(runtimeConfig.companion.display_subtitle_enabled ?? true)}
                title="字幕显示的语言"
                options={[{ value: "ja", label: "日本語" }, { value: "zh", label: "中文" }, { value: "en", label: "English" }]}
              />
              <div className="text-[var(--elaina-text-muted)]">引擎回退</div>
              <label className="flex items-center gap-2 px-3 py-2 rounded-lg bg-[var(--elaina-bg-deep)]/60 border border-[var(--elaina-border-glass)]">
                <input
                  type="checkbox"
                  checked={runtimeConfig.companion.tts_cross_engine_fallback ?? true}
                  onChange={(e) => onUpdateCompanion({ tts_cross_engine_fallback: e.target.checked })}
                />
                <span>TTS 主引擎失败时回退到备用引擎</span>
              </label>
              <div className="text-[var(--elaina-text-muted)]">引擎保温</div>
              <Select
                value={String(runtimeConfig.companion.tts_idle_unload_minutes ?? 10)}
                onChange={(minutes) => onUpdateCompanion({ tts_idle_unload_minutes: Number(minutes) })}
                className={modelInputClass}
                title="空闲多久后关闭语音引擎进程；引擎常驻时每个约占用数百 MB 到 1 GB 以上"
                options={[
                  { value: "2", label: "2 分钟（最省内存）" },
                  { value: "5", label: "5 分钟" },
                  { value: "10", label: "10 分钟（默认）" },
                  { value: "30", label: "30 分钟（切换更快）" },
                  { value: "0", label: "从不卸载（最省等待）" },
                ]}
              />
            </div>
          </div>

          </>}
          {preferenceView === "window" && <>
          <div className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/25 p-3.5 flex flex-col gap-3">
            <div className="text-xs font-bold text-[var(--elaina-text-main)] border-b border-[var(--elaina-border-glass)] pb-2">本地运行</div>
            <div className="grid grid-cols-[minmax(80px,auto)_1fr] gap-2.5 items-center">
              <div className="text-[var(--elaina-text-muted)]">会话 ID</div>
              <input value={runtimeConfig.companion.session_id} onChange={(e) => onUpdateCompanion({ session_id: e.target.value })} className={modelInputClass} placeholder="例如 default" title="记忆会话 ID，不同 ID 会分开保存对话上下文" />
              <div className="text-[var(--elaina-text-muted)]">看板娘清晰度</div>
              <Select
                value={String(normalizeMascotRenderScale(runtimeConfig.companion.mascot_render_scale))}
                onChange={(scale) => onUpdateCompanion({ mascot_render_scale: Number(scale) })}
                className={modelInputClass}
                title="控制 Canvas 渲染分辨率上限；更高档位会增加显存与合成负载"
                options={[{ value: "2", label: "清晰 (2.0x，默认)" }, { value: "2.5", label: "超清 (2.5x)" }, { value: "3", label: "极致 (3.0x)" }]}
              />
            </div>
          </div>

          <div className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/25 p-3.5 flex flex-col gap-3">
            <div className="text-xs font-bold text-[var(--elaina-text-main)] border-b border-[var(--elaina-border-glass)] pb-2">窗口行为</div>
            <div className="grid grid-cols-[minmax(80px,auto)_1fr] gap-2.5 items-center">
              <div className="text-[var(--elaina-text-muted)]">窗口置顶</div>
              <label className="flex items-center gap-2 px-3 py-2 rounded-lg bg-[var(--elaina-bg-deep)]/60 border border-[var(--elaina-border-glass)]">
                <input type="checkbox" checked={runtimeConfig.companion.always_on_top ?? true} onChange={(e) => onUpdateCompanion({ always_on_top: e.target.checked })} />
                <span className="text-[var(--elaina-text-main)]">窗口保持最上层</span>
              </label>
              <div className="col-span-2 text-[var(--elaina-text-muted)]">
                主界面默认使用整个桌面工作区。拖动看板娘或界面内空白处移动整组内容；解锁布局后可在整个工作区摆放组件。还原为普通窗口后可拖动窗口边缘调整大小。在看板娘或空白处滚动滚轮，可整体缩放看板娘、气泡和按钮；缩放时浮现大小滑条，停止操作两秒后自动隐藏。尺寸自动记忆。
              </div>
              <label htmlFor="companion-escape-action" className="text-[var(--elaina-text-muted)]">Esc 最外层操作</label>
              <Select id="companion-escape-action" name="companion_escape_action"
                value={runtimeConfig.companion.escape_action ?? "minimize"}
                onChange={(action) => onUpdateCompanion({ escape_action: action as "minimize" | "hide" })}
                className={modelInputClass}
                options={[{ value: "minimize", label: "最小化窗口" }, { value: "hide", label: "隐藏到托盘" }]} />
              <div className="col-span-2 text-[var(--elaina-text-muted)]">Ctrl＋Space 呼唤伊蕾娜；Esc 逐层收起。输入框内 ↑／↓ 选择历史文本。</div>
              <div className="text-[var(--elaina-text-muted)]">Linux 模式</div>
              <Select value={runtimeConfig.companion.linux_window_mode || "desktop_overlay"} onChange={(linux_window_mode) => onUpdateCompanion({ linux_window_mode })} className={modelInputClass}
                options={[{ value: "desktop_overlay", label: "桌面画布模式" }, { value: "normal_window", label: "普通窗口模式" }, { value: "diagnostic_safe", label: "安全诊断模式" }]} />
            </div>
          </div>
          <NavigationEditor navigationProps={navigationProps} />
          </>}
        </div>
      )}
    </>
  );
};

// ── Navigation Editor ────────────────────────────────────────────────

function NavigationEditor({ navigationProps }: { navigationProps: ReturnType<typeof useNavigationConfig> }) {
  const { getEditableConfig, updateCustomConfig, resetToDefault, customConfig } = navigationProps;
  const [draft, setDraft] = React.useState<CustomNavigationConfig | null>(null);

  React.useEffect(() => {
    setDraft(getEditableConfig());
  }, [customConfig]);

  if (!draft) return null;

  const moveChapter = (idx: number, dir: 1 | -1) => {
    const newChapters = [...(draft.chapters || [])];
    if (idx + dir >= 0 && idx + dir < newChapters.length) {
      const temp = newChapters[idx];
      newChapters[idx] = newChapters[idx + dir];
      newChapters[idx + dir] = temp;
      setDraft({ ...draft, chapters: newChapters });
    }
  };

  const moveTab = (chapterIdx: number, tabIdx: number, dir: 1 | -1) => {
    const newChapters = [...draft.chapters];
    const tabs = [...newChapters[chapterIdx].tabs];
    if (tabIdx + dir >= 0 && tabIdx + dir < tabs.length) {
      const temp = tabs[tabIdx];
      tabs[tabIdx] = tabs[tabIdx + dir];
      tabs[tabIdx + dir] = temp;
      newChapters[chapterIdx].tabs = tabs;
      setDraft({ ...draft, chapters: newChapters });
    }
  };

  const setChapterTitle = (idx: number, val: string) => {
    const newChapters = [...(draft.chapters || [])];
    if (newChapters[idx]) {
      newChapters[idx].customTitle = val;
      setDraft({ ...draft, chapters: newChapters });
    }
  };

  const setTabLabel = (key: string, val: string) => {
    const newTabs = { ...(draft.tabs || {}) };
    if (newTabs[key]) {
      newTabs[key].customLabel = val;
      setDraft({ ...draft, tabs: newTabs });
    }
  };

  const handleSave = () => {
    updateCustomConfig(draft);
  };

  return (
    <div className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/25 p-3.5 flex flex-col gap-3 mt-4">
      <div className="flex items-center justify-between border-b border-[var(--elaina-border-glass)] pb-2">
        <div className="text-xs font-bold text-[var(--elaina-text-main)]">魔导书排版 (Navigation Layout)</div>
        <div className="flex gap-2">
          <button
            onClick={resetToDefault}
            className="px-2 py-1 text-[10px] rounded bg-red-500/20 text-red-200 border border-red-500/30 hover:bg-red-500/40 transition-colors"
          >
            恢复默认
          </button>
          <button
            onClick={handleSave}
            className="px-2 py-1 text-[10px] rounded bg-emerald-500/20 text-emerald-200 border border-emerald-500/30 hover:bg-emerald-500/40 transition-colors"
          >
            应用排版
          </button>
        </div>
      </div>
      <div className="flex flex-col gap-4 max-h-[400px] overflow-y-auto pr-2">
        {draft.chapters?.map((chapter, cIdx) => (
          <div key={chapter.id} className="rounded-lg border border-[var(--elaina-border-glass)] bg-black/10 p-2">
            <div className="flex items-center gap-2 mb-2">
              <div className="flex flex-col gap-0.5">
                <button onClick={() => moveChapter(cIdx, -1)} disabled={cIdx === 0} className="text-white/40 hover:text-white disabled:opacity-20">▲</button>
                <button onClick={() => moveChapter(cIdx, 1)} disabled={cIdx === draft.chapters.length - 1} className="text-white/40 hover:text-white disabled:opacity-20">▼</button>
              </div>
              <input
                type="text"
                value={chapter.customTitle}
                onChange={(e) => setChapterTitle(cIdx, e.target.value)}
                className="flex-1 bg-transparent border-b border-[var(--elaina-gold)]/30 text-sm font-bold text-[var(--elaina-gold)] outline-none focus:border-[var(--elaina-gold)]"
                placeholder="章节名称"
              />
            </div>
            <div className="pl-6 flex flex-col gap-1.5">
              {chapter.tabs?.map((tabKey, tIdx) => {
                const tabDef = draft.tabs ? draft.tabs[tabKey] : undefined;
                if (!tabDef) return null;
                return (
                  <div key={tabKey} className="flex items-center gap-2">
                    <div className="flex gap-1">
                      <button onClick={() => moveTab(cIdx, tIdx, -1)} disabled={tIdx === 0} className="text-[10px] text-white/40 hover:text-white disabled:opacity-20">↑</button>
                      <button onClick={() => moveTab(cIdx, tIdx, 1)} disabled={tIdx === chapter.tabs.length - 1} className="text-[10px] text-white/40 hover:text-white disabled:opacity-20">↓</button>
                    </div>
                    <input
                      type="text"
                      value={tabDef.customLabel}
                      onChange={(e) => setTabLabel(tabKey, e.target.value)}
                      className="w-32 bg-white/5 border border-white/10 rounded px-2 py-0.5 text-xs text-white outline-none focus:border-white/30"
                    />
                    <span className="text-[9px] font-mono text-[var(--elaina-text-muted)]">[{tabKey}]</span>
                  </div>
                );
              })}
            </div>
          </div>
        ))}
      </div>
      <div className="text-[10px] text-[var(--elaina-text-muted)] leading-relaxed mt-1">
        修改名称和顺序后点击“应用排版”生效。这些配置将保存在本地缓存中。
      </div>
    </div>
  );
};
