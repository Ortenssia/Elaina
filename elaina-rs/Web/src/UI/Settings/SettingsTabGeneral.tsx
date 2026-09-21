import React from "react";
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
  type RuntimeConfig,
  type ModelRoute,
  type ProviderConfig,
  type CompanionConfig,
  type TtsActivationState,
  type TtsModelCatalogEntry,
  type TtsProviderMatrixEntry,
} from "../../Service/tts";
import { type useNavigationConfig, type CustomNavigationConfig } from "./useNavigationConfig";
import type { RouteKey, SettingsTab } from "../../Service/settingsTypes";
import type {
  ProviderDescriptor,
  CapabilityDescriptor,
  ModelCatalogProvider,
  ModelCatalogSnapshot,
  ModelCatalogStatus,
} from "../../Service/commandBus";

interface SettingsTabGeneralProps {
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
  onRouteProviderOptions: (key: RouteKey) => string[];
  onRouteModelOptions: (key: RouteKey) => string[];
  onRouteModelWarnings: (key: RouteKey) => Record<string, string>;
  onUpdateProvider: (name: string, patch: Partial<ProviderConfig>) => void;
  onAddProvider: (name: string) => void;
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
  navigationProps: ReturnType<typeof useNavigationConfig>;
}

interface ProviderNameInputProps {
  name: string;
  onRename: (oldName: string, newName: string) => void;
}

const routeGroups: {
  title: string;
  subtitle: string;
  accent: string;
  routes: [RouteKey, string, string][];
}[] = [
  {
    title: "推理模型",
    subtitle: "决定 Elaina 怎样理解、推理与回应。",
    accent: "from-amber-300/22 to-purple-400/10",
    routes: [
      ["reason_primary", "主推理核心", "日常对话、角色回应和主要推理都会先经过这里。"],
      ["reason_backup", "备用推理核心", "主模型失败或需要更稳妥输出时接管。"],
    ],
  },
  {
    title: "感知模型",
    subtitle: "把外部世界转成可被理解的上下文。",
    accent: "from-cyan-300/20 to-blue-500/10",
    routes: [
      ["vision_primary", "视觉观测", "桌面、相机和图片理解使用的多模态模型。"],
      ["asr_primary", "语音听写", "把你的声音转写成可进入对话的文本。"],
    ],
  },
  {
    title: "语音合成",
    subtitle: "决定 Elaina 用哪一种声音回应你。",
    accent: "from-pink-300/20 to-violet-500/10",
    routes: [["tts_primary", "语音合成", "把日语或双语文本炼成角色语音。"]],
  },
];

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
  
  React.useEffect(() => {
    setVal(name);
  }, [name]);
  
  const handleBlur = () => {
    if (val.trim() && val !== name) {
      onRename(name, val.trim());
    } else {
      setVal(name);
    }
  };
  
  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter") {
      (e.target as HTMLInputElement).blur();
    } else if (e.key === "Escape") {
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

interface RouteCardProps {
  routeKey: RouteKey;
  label: string;
  description: string;
  route: ModelRoute;
  providerOptions: string[];
  modelOptions: string[];
  modelWarnings: Record<string, string>;
  syncing: boolean;
  onSync: () => void;
  onCommitManualModel: (model: string) => void;
  onUpdateRoute: (key: RouteKey, patch: Partial<ModelRoute>) => void;
  runtimeConfig: RuntimeConfig | null;
  ttsProviderMatrix: TtsProviderMatrixEntry[];
  onActivateTtsProvider: (provider: string, model: string, language: string) => void;
  ttsActivationState?: TtsActivationState | null;
  voiceLanguage?: string;
  onVoiceLanguageChange?: (language: string) => void;
  isActiveTtsRoute?: boolean;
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
  providerOptions,
  modelOptions,
  modelWarnings,
  syncing,
  onSync,
  onCommitManualModel,
  onUpdateRoute,
  runtimeConfig,
  ttsProviderMatrix,
  onActivateTtsProvider,
  ttsActivationState = null,
  voiceLanguage,
  onVoiceLanguageChange,
  isActiveTtsRoute = false,
}) => {
  const activationBusy = Boolean(
    ttsActivationState && !TERMINAL_ACTIVATION_PHASES.has(ttsActivationState.phase),
  );
  const providerCap = ttsProviderMatrix.find(
    (entry) => normalizeTtsProvider(entry.capability.id) === normalizeTtsProvider(route.provider)
  )?.capability;
  const datalistId = `${routeKey}_model_options`;
  const modelWarning = modelWarnings[route.model];
  const [modelEdited, setModelEdited] = React.useState(false);

  return (
    <article className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/20 p-3.5">
      <div className="mb-2.5 flex items-start justify-between gap-3">
        <div className="min-w-0">
          <div className="text-sm font-bold text-[var(--elaina-text-main)]">{label}</div>
          <div className="mt-0.5 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">{description}</div>
        </div>
        <div className="flex flex-shrink-0 items-center gap-1.5">
          {routeKey !== "tts_primary" && (
            <button
              onClick={onSync}
              disabled={syncing || !route.provider}
              title="重新拉取该提供商的最新模型列表"
              className="rounded-full border border-[var(--elaina-gold)]/35 bg-[var(--elaina-gold)]/10 px-2 py-0.5 text-[10px] font-bold text-[var(--elaina-gold)] transition-colors hover:bg-[var(--elaina-gold)]/20 disabled:cursor-not-allowed disabled:opacity-45"
            >
              {syncing ? "同步中" : "同步"}
            </button>
          )}
          <span className={`flex-shrink-0 rounded-full border px-2 py-0.5 text-[10px] font-bold ${
            routeKey === "tts_primary" && isActiveTtsRoute
              ? "border-emerald-300/25 bg-emerald-400/10 text-emerald-200"
              : routeStatusClass(route)
          }`}>
            {routeKey === "tts_primary" ? (isActiveTtsRoute ? "当前引擎" : "待启用") : routeStatusLabel(route)}
          </span>
        </div>
      </div>
      <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
        <label className="min-w-0">
          <span className="mb-1 block text-[10px] font-bold tracking-[0.12em] text-[var(--elaina-gold)]/80">
            提供商
          </span>
          <select
            name={`${routeKey}_provider`}
            value={route.provider}
            disabled={activationBusy}
            onChange={(e) => {
              const provider = e.target.value;
              onUpdateRoute(routeKey, { provider });
              
              if (routeKey === "tts_primary" && runtimeConfig) {
                const rememberedLanguage = ttsProviderLookupKeys(provider)
                  .map((key) => runtimeConfig.companion.tts_provider_language_preferences?.[key])
                  .find(Boolean);
                const cap = ttsProviderMatrix.find(
                  (entry) => normalizeTtsProvider(entry.capability.id) === normalizeTtsProvider(provider)
                )?.capability;
                const tts_speech_language = rememberedLanguage || cap?.default_language || "ja";
                onVoiceLanguageChange?.(tts_speech_language);
              }
            }}
            className={modelInputClass}
          >
            {providerOptions.map((provider) => (
              <option key={provider} value={provider}>
                {provider}
              </option>
            ))}
          </select>
        </label>
        <label className="min-w-0">
          <span className="mb-1 block text-[10px] font-bold tracking-[0.12em] text-[var(--elaina-gold)]/80">
            模型名称
          </span>
          <input
            name={`${routeKey}_model`}
            list={datalistId}
            value={route.model}
            disabled={activationBusy}
            onChange={(e) => { setModelEdited(true); onUpdateRoute(routeKey, { model: e.target.value }); }}
            onBlur={(e) => {
              const typed = e.target.value.trim();
              if (modelEdited && typed && !modelOptions.includes(typed)) {
                onCommitManualModel(typed);
              }
              setModelEdited(false);
            }}
            placeholder="从列表选择，或直接输入模型 ID"
            title="可直接输入模型 ID；不在列表中的模型会记入手动条目"
            className={modelInputClass}
          />
          <datalist id={datalistId}>
            {modelOptions.map((model) => (
              <option key={model} value={model} />
            ))}
          </datalist>
          {modelWarning && (
            <span className="mt-1 block text-[10px] leading-relaxed text-amber-200/85">
              ⚠ {modelWarning}，仍可继续使用
            </span>
          )}
        </label>
        {routeKey === "tts_primary" && providerCap && (
          <label className="col-span-full min-w-0 mt-1 block">
            <span className="mb-1 block text-[10px] font-bold tracking-[0.12em] text-[var(--elaina-gold)]/80">
              语音语言
            </span>
            <select
              name={`${routeKey}_voice_language`}
              value={voiceLanguage || runtimeConfig?.companion.tts_speech_language || "ja"}
              disabled={activationBusy}
              onChange={(e) => onVoiceLanguageChange?.(e.target.value)}
              className={modelInputClass}
            >
              {providerCap.normal_ui_languages.map((lang) => (
                <option key={lang} value={lang}>
                  {LANGUAGE_LABELS[lang] || lang}
                </option>
              ))}
            </select>
          </label>
        )}
        {routeKey === "tts_primary" && (
          <>
          <ActivationFeedback state={ttsActivationState} provider={route.provider} />
          <div className="col-span-full flex justify-end mt-2">
            <button
              onClick={() => onActivateTtsProvider(route.provider, route.model, voiceLanguage || "ja")}
              disabled={activationBusy || !route.model}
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

interface GptSovitsRouteCardProps {
  routeKey: RouteKey;
  label: string;
  description: string;
  route: ModelRoute;
  providerOptions: string[];
  modelOptions: string[];
  onUpdateRoute: (key: RouteKey, patch: Partial<ModelRoute>) => void;
  runtimeConfig: RuntimeConfig | null;
  ttsProviderMatrix: import("../../Service/tts").TtsProviderMatrixEntry[];
  ttsCatalogEntry?: import("../../Service/tts").TtsModelCatalogEntry;
  onActivateTtsProvider: (provider: string, model: string, language: string) => void;
  ttsActivationState: TtsActivationState | null;
  voiceLanguage: string;
  onVoiceLanguageChange: (language: string) => void;
  isActiveTtsRoute: boolean;
}

const GptSovitsRouteCard: React.FC<GptSovitsRouteCardProps> = ({
  routeKey,
  label,
  description,
  route,
  providerOptions,
  modelOptions,
  onUpdateRoute,
  runtimeConfig,
  ttsProviderMatrix,
  ttsCatalogEntry,
  onActivateTtsProvider,
  ttsActivationState,
  voiceLanguage,
  onVoiceLanguageChange,
  isActiveTtsRoute,
}) => {
  const activationBusy = Boolean(
    ttsActivationState && !TERMINAL_ACTIVATION_PHASES.has(ttsActivationState.phase),
  );
  const weights = parseGptSovitsModel(route.model);
  
  let gptOpts = gptWeightOptions(modelOptions);
  let sovitsOpts = sovitsWeightOptions(modelOptions);
  
  if (ttsCatalogEntry && ttsCatalogEntry.type === "gpt-sovits") {
    gptOpts = [...ttsCatalogEntry.gpt_weights];
    sovitsOpts = [...ttsCatalogEntry.sovits_weights];
  }

  const providerCap = ttsProviderMatrix.find(
    (entry) => normalizeTtsProvider(entry.capability.id) === normalizeTtsProvider(route.provider)
  )?.capability;

  return (
    <article className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/20 p-3.5">
      <div className="mb-2.5 flex items-start justify-between gap-3">
        <div className="min-w-0">
          <div className="text-sm font-bold text-[var(--elaina-text-main)]">{label}</div>
          <div className="mt-0.5 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">{description}</div>
        </div>
        <span className={`flex-shrink-0 rounded-full border px-2 py-0.5 text-[10px] font-bold ${
          isActiveTtsRoute
            ? "border-emerald-300/25 bg-emerald-400/10 text-emerald-200"
            : routeStatusClass(route)
        }`}>
          {isActiveTtsRoute ? "当前引擎" : "待启用"}
        </span>
      </div>
      <label className="mb-2.5 block min-w-0">
        <span className="mb-1 block text-[10px] font-bold tracking-[0.12em] text-[var(--elaina-gold)]/80">
          提供商
        </span>
        <select
          name={`${routeKey}_provider`}
          value={route.provider}
          disabled={activationBusy}
          onChange={(e) => {
            const provider = e.target.value;
            onUpdateRoute(routeKey, { provider });
            
            if (routeKey === "tts_primary" && runtimeConfig) {
              const rememberedLanguage = ttsProviderLookupKeys(provider)
                .map((key) => runtimeConfig.companion.tts_provider_language_preferences?.[key])
                .find(Boolean);
              const cap = ttsProviderMatrix.find(
                (entry) => normalizeTtsProvider(entry.capability.id) === normalizeTtsProvider(provider)
              )?.capability;
              const tts_speech_language = rememberedLanguage || cap?.default_language || "ja";
              onVoiceLanguageChange(tts_speech_language);
            }
          }}
          className={modelInputClass}
        >
          {providerOptions.map((provider) => (
            <option key={provider} value={provider}>
              {provider}
            </option>
          ))}
        </select>
      </label>
      <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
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
          <select
            name={`${routeKey}_gpt_weight`}
            value={weights.gptWeight}
            disabled={activationBusy}
            onChange={(e) =>
              onUpdateRoute(routeKey, {
                model: joinGptSovitsModel(
                  e.target.value,
                  weights.sovitsWeight === "default"
                    ? (sovitsOpts[0] ?? "default")
                    : weights.sovitsWeight,
                ),
              })
            }
            className={modelInputClass}
          >
            <option value="default" disabled>请选择 GPT 权重</option>
            {gptOpts.map((g) => (
              <option key={g} value={g}>
                {g}
              </option>
            ))}
          </select>
        </label>
        <label className="min-w-0">
          <span className="mb-1 block text-[10px] font-bold tracking-[0.12em] text-[var(--elaina-gold)]/80">
            SoVITS 权重
          </span>
          <select
            name={`${routeKey}_sovits_weight`}
            value={weights.sovitsWeight}
            disabled={activationBusy}
            onChange={(e) =>
              onUpdateRoute(routeKey, {
                model: joinGptSovitsModel(
                  weights.gptWeight === "default"
                    ? (gptOpts[0] ?? "default")
                    : weights.gptWeight,
                  e.target.value,
                ),
              })
            }
            className={modelInputClass}
          >
            <option value="default" disabled>请选择 SoVITS 权重</option>
            {sovitsOpts.map((s) => (
              <option key={s} value={s}>
                {s}
              </option>
            ))}
          </select>
        </label>
        {routeKey === "tts_primary" && providerCap && (
          <label className="col-span-full min-w-0 mt-1 block">
            <span className="mb-1 block text-[10px] font-bold tracking-[0.12em] text-[var(--elaina-gold)]/80">
              语音语言
            </span>
            <select
              name={`${routeKey}_voice_language`}
              value={voiceLanguage}
              disabled={activationBusy}
              onChange={(e) => onVoiceLanguageChange(e.target.value)}
              className={modelInputClass}
            >
              {providerCap.normal_ui_languages.map((lang) => (
                <option key={lang} value={lang}>
                  {LANGUAGE_LABELS[lang] || lang}
                </option>
              ))}
            </select>
          </label>
        )}
        {routeKey === "tts_primary" && (
          <>
          <ActivationFeedback state={ttsActivationState} provider={route.provider} />
          <div className="col-span-full flex justify-end mt-2">
            <button
              onClick={() => onActivateTtsProvider(route.provider, route.model, voiceLanguage)}
              disabled={activationBusy || weights.gptWeight === "default" || weights.sovitsWeight === "default"}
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
  tab: settingsTab,
  runtimeConfig,
  registeredProviders,
  registeredCapabilities,
  catalogLoading,
  syncingState,
  syncingAll,
  ttsProviderMatrix,
  onUpdateRoute,
  onRouteProviderOptions,
  onRouteModelOptions,
  onRouteModelWarnings,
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
}) => {
  const [showAddProviderForm, setShowAddProviderForm] = React.useState(false);
  const [newProviderName, setNewProviderName] = React.useState("");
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

  if (settingsTab !== "models" && settingsTab !== "preferences") {
    return null;
  }

  return (
    <>
      {settingsTab === "models" && (
        <div className="flex flex-col gap-4 text-sm mb-6">
          <div className="flex flex-wrap justify-between items-center gap-2 rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/25 px-3.5 py-2.5">
            <div>
              <div className="text-sm font-bold text-[var(--elaina-text-main)]">1 · 连接与模型列表</div>
              <div className="mt-0.5 text-[10px] text-[var(--elaina-text-muted)]">刷新使用当前填写的地址和密钥。修改后请点击页面底部“保存”；连接改动重启应用后用于对话。</div>
            </div>
            {!showAddProviderForm && (
              <button
                onClick={() => {
                  setNewProviderName("");
                  setShowAddProviderForm(true);
                }}
                className="px-3 py-1.5 text-xs font-bold text-white bg-[var(--elaina-primary)]/80 hover:bg-[var(--elaina-primary)] rounded-lg transition-all"
              >
                添加提供商
              </button>
            )}
            {showAddProviderForm && (
              <div className="flex items-center gap-2">
                <input
                  value={newProviderName}
                  onChange={(e) => setNewProviderName(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && newProviderName.trim()) {
                      onAddProvider(newProviderName.trim());
                      setShowAddProviderForm(false);
                      setNewProviderName("");
                    } else if (e.key === "Escape") {
                      setShowAddProviderForm(false);
                      setNewProviderName("");
                    }
                  }}
                  placeholder="例如 CustomAPI"
                  autoFocus
                  className="px-3 py-1.5 text-xs rounded-lg bg-[var(--elaina-bg-deep)]/60 border border-[var(--elaina-border-glass)] text-[var(--elaina-text-main)] w-40 focus:outline-none focus:ring-1 focus:ring-[var(--elaina-gold)]/50"
                />
                <button
                  onClick={() => {
                    if (newProviderName.trim()) {
                      onAddProvider(newProviderName.trim());
                      setShowAddProviderForm(false);
                      setNewProviderName("");
                    }
                  }}
                  disabled={!newProviderName.trim()}
                  className="px-3 py-1.5 text-xs font-bold text-white bg-emerald-600/80 hover:bg-emerald-500 disabled:opacity-50 rounded-lg transition-all"
                >
                  确认
                </button>
                <button
                  onClick={() => {
                    setShowAddProviderForm(false);
                    setNewProviderName("");
                  }}
                  className="px-3 py-1.5 text-xs font-bold text-[var(--elaina-text-muted)] bg-white/5 hover:bg-white/10 rounded-lg transition-all"
                >
                  取消
                </button>
              </div>
            )}
          </div>

          {runtimeConfig &&
            Object.entries(runtimeConfig.providers).map(([name, provider]) => {
              const entry = catalogEntryFor(name);
              const status: ModelCatalogStatus = entry?.status ?? "never";
              return (
              <div
                key={name}
                className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/20 p-3.5"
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
                    <span className="rounded-full border border-blue-300/25 bg-blue-400/10 px-2 py-0.5 text-[10px] font-bold text-blue-200">
                      OpenAI-compatible
                    </span>
                  </div>
                </div>

                <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                  <label className="min-w-0">
                    <span className="mb-1 block text-[10px] font-bold tracking-[0.12em] text-[var(--elaina-gold)]/80">
                      接口地址
                    </span>
                    <input
                      value={provider.base_url}
                      onChange={(e) => onUpdateProvider(name, { base_url: e.target.value })}
                      className={modelInputClass}
                      placeholder="例如 https://api.deepseek.com 或 http://127.0.0.1:1234/v1"
                      title="接口地址 Base URL，例如 OpenAI-compatible 服务地址"
                    />
                  </label>
                  <label className="min-w-0">
                    <span className="mb-1 block text-[10px] font-bold tracking-[0.12em] text-[var(--elaina-gold)]/80">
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
                  <label>
                    <span className="mb-1 block text-[10px] font-bold tracking-[0.12em] text-[var(--elaina-text-muted)]">
                      超时秒数
                    </span>
                    <input
                      type="number"
                      value={provider.timeout_seconds}
                      onChange={(e) => onUpdateProvider(name, { timeout_seconds: Number(e.target.value) })}
                      className={modelInputClass}
                      placeholder="秒"
                      title="请求超时秒数"
                    />
                  </label>
                  <label>
                    <span className="mb-1 block text-[10px] font-bold tracking-[0.12em] text-[var(--elaina-text-muted)]">
                      最大输出
                    </span>
                    <input
                      type="number"
                      value={provider.max_tokens}
                      onChange={(e) => onUpdateProvider(name, { max_tokens: Number(e.target.value) })}
                      className={modelInputClass}
                      placeholder="max tokens"
                      title="模型最大输出 token 数"
                    />
                  </label>
                  <label>
                    <span className="mb-1 block text-[10px] font-bold tracking-[0.12em] text-[var(--elaina-text-muted)]">
                      温度
                    </span>
                    <input
                      type="number"
                      step="0.05"
                      value={provider.temperature}
                      onChange={(e) => onUpdateProvider(name, { temperature: Number(e.target.value) })}
                      className={modelInputClass}
                      placeholder="0.0-1.0"
                      title="采样温度，越高越发散"
                    />
                  </label>
                </div>

                <div className="mt-2.5 flex gap-2">
                  <button
                    onClick={() => onSyncProvider(name)}
                    disabled={syncingAll || Boolean(syncingState[name]) || !provider.base_url.trim()}
                    title="按当前地址和密钥刷新；仅同一来源失败时保留上次结果"
                    className="px-3 py-1.5 text-[10px] font-bold text-white bg-[var(--elaina-primary)]/70 hover:bg-[var(--elaina-primary)] disabled:opacity-50 rounded-lg transition-all"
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
          <div className="rounded-lg border border-[var(--elaina-border-glass)]/60 bg-[var(--elaina-bg-deep)]/15 px-3 py-2 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">
            Base URL 是兼容 OpenAI 的接口根地址；API Key 是对应服务密钥；超时秒数控制等待多久；最大输出控制回复长度上限；温度越高，回复越随机。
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
                    className="px-2 py-0.5 rounded-md bg-purple-500/15 border border-purple-500/25 text-purple-200 text-[10px] font-mono"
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
      )}

      {settingsTab === "models" && (
        <div className="flex flex-col gap-3.5 text-xs">
          {runtimeConfig ? (
            <>
              <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/25 px-3.5 py-2.5">
                <div className="min-w-0">
                  <div className="text-xs font-bold text-[var(--elaina-text-main)]">2 · 模型用途与路由</div>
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
                  className="rounded-lg border border-[var(--elaina-gold)]/40 bg-[var(--elaina-gold)]/15 px-3 py-1.5 text-[10px] font-bold text-[var(--elaina-gold)] transition-colors hover:bg-[var(--elaina-gold)]/25 disabled:cursor-not-allowed disabled:opacity-45"
                >
                  {syncingAll ? "刷新中…" : "刷新全部模型"}
                </button>
              </div>
              <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
                <div className="rounded-xl border border-[var(--elaina-gold)]/20 bg-[var(--elaina-gold)]/8 px-3 py-2.5">
                  <div className="text-[10px] font-bold tracking-[0.12em] text-[var(--elaina-gold)]/80">主推理</div>
                  <div className="mt-0.5 truncate text-sm font-bold text-[var(--elaina-text-main)]">
                    {runtimeConfig.reason_primary.provider || "未选择"}
                  </div>
                  <div className="truncate text-[10px] text-[var(--elaina-text-muted)]">{runtimeConfig.reason_primary.model || "未配置模型"}</div>
                </div>
                <div className="rounded-xl border border-cyan-300/20 bg-cyan-400/8 px-3 py-2.5">
                  <div className="text-[10px] font-bold tracking-[0.12em] text-cyan-200/80">感知</div>
                  <div className="mt-0.5 truncate text-sm font-bold text-[var(--elaina-text-main)]">
                    {runtimeConfig.vision_primary.provider || "未选择"}
                  </div>
                  <div className="truncate text-[10px] text-[var(--elaina-text-muted)]">{runtimeConfig.vision_primary.model || "未配置模型"}</div>
                </div>
                <div className="rounded-xl border border-pink-300/20 bg-pink-400/8 px-3 py-2.5">
                  <div className="text-[10px] font-bold tracking-[0.12em] text-pink-200/80">语音</div>
                  <div className="mt-0.5 truncate text-sm font-bold text-[var(--elaina-text-main)]">
                    {runtimeConfig.tts_primary.provider || "未选择"}
                  </div>
                  <div className="truncate text-[10px] text-[var(--elaina-text-muted)]">{runtimeConfig.tts_primary.model || "未配置模型"}</div>
                </div>
              </div>

              {routeGroups.map((group) => (
                <section key={group.title} className="overflow-hidden rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/20">
                  <div className={`border-b border-[var(--elaina-border-glass)] bg-gradient-to-r ${group.accent} px-3.5 py-2.5`}>
                    <div className="text-xs font-bold text-[var(--elaina-text-main)]">{group.title}</div>
                    <div className="mt-0.5 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">{group.subtitle}</div>
                  </div>
                  <div className="grid gap-2.5 p-3">
                    {group.routes.map(([key, label, description]) => {
                      const route = key === "tts_primary" ? ttsDraft : runtimeConfig[key];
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
                      const isGptSovits = key === "tts_primary" && isGptSovitsProvider(route.provider);
                      if (isGptSovits) {
                        return (
                          <GptSovitsRouteCard
                            key={key}
                            routeKey={key}
                            label={label}
                            description={description}
                            route={route}
                            providerOptions={onRouteProviderOptions(key)}
                            modelOptions={modelOptions}
                            onUpdateRoute={updateTtsDraft}
                            runtimeConfig={runtimeConfig}
                            ttsProviderMatrix={ttsProviderMatrix}
                            ttsCatalogEntry={catalogEntry}
                            onActivateTtsProvider={onActivateTtsProvider}
                            ttsActivationState={ttsActivationState}
                            voiceLanguage={ttsDraftLanguage}
                            onVoiceLanguageChange={setTtsDraftLanguage}
                            isActiveTtsRoute={isActiveTtsRoute}
                          />
                        );
                      }
                      return (
                        <RouteCard
                          key={key}
                          routeKey={key}
                          label={label}
                          description={description}
                          route={route}
                          providerOptions={onRouteProviderOptions(key)}
                          modelOptions={modelOptions}
                          modelWarnings={onRouteModelWarnings(key)}
                          syncing={syncingAll || Boolean(syncingState[route.provider])}
                          onSync={() => onSyncProvider(route.provider)}
                          onCommitManualModel={(model) => onCommitManualModel(route.provider, model)}
                          onUpdateRoute={key === "tts_primary" ? updateTtsDraft : onUpdateRoute}
                          runtimeConfig={runtimeConfig}
                          ttsProviderMatrix={ttsProviderMatrix}
                          onActivateTtsProvider={onActivateTtsProvider}
                          ttsActivationState={key === "tts_primary" ? ttsActivationState : null}
                          voiceLanguage={key === "tts_primary" ? ttsDraftLanguage : undefined}
                          onVoiceLanguageChange={key === "tts_primary" ? setTtsDraftLanguage : undefined}
                          isActiveTtsRoute={isActiveTtsRoute}
                        />
                      );
                    })}
                  </div>
                </section>
              ))}
            </>
          ) : (
            <div className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/20 px-4 py-8 text-center text-[var(--elaina-text-muted)] text-xs">
              还没有载入运行时配置。
            </div>
          )}
        </div>
      )}

      {settingsTab === "preferences" && runtimeConfig && (
        <div className="flex flex-col gap-3 text-xs">
          <div className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/25 p-3.5 flex flex-col gap-3">
            <div className="text-xs font-bold text-[var(--elaina-text-main)] border-b border-[var(--elaina-border-glass)] pb-2">输入与回应</div>
            <div className="grid grid-cols-[minmax(80px,auto)_1fr] gap-2.5 items-center">
              <div className="text-[var(--elaina-text-muted)]">麦克风模式</div>
              <select value={runtimeConfig.companion.mic_mode} onChange={(e) => onUpdateCompanion({ mic_mode: e.target.value })} className={modelInputClass}>
                <option value="quick">quick</option>
                <option value="push_to_talk">push_to_talk</option>
                <option value="continuous">continuous</option>
              </select>
              <div className="text-[var(--elaina-text-muted)]">显示模式</div>
              <select
                value={runtimeConfig.companion.response_display_mode || "instant"}
                onChange={(e) => onUpdateCompanion({ response_display_mode: e.target.value })}
                className={modelInputClass}
              >
                <option value="instant">立刻显示气泡</option>
                <option value="voice_sync">声音启动时 reveal 气泡</option>
              </select>
              <div className="text-[var(--elaina-text-muted)]">交互语言</div>
              <select value={runtimeConfig.companion.interaction_language} onChange={(e) => onUpdateCompanion({ interaction_language: e.target.value })} className={modelInputClass} title="控制气泡优先显示中文、日语或中日双语">
                {INTERACTION_LANGUAGE_OPTIONS.map((option) => (
                  <option key={option.value} value={option.value}>{option.label}</option>
                ))}
              </select>
            </div>
          </div>

          <div className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/25 p-3.5 flex flex-col gap-3">
            <div className="text-xs font-bold text-[var(--elaina-text-main)] border-b border-[var(--elaina-border-glass)] pb-2">显示与 TTS 语言</div>
            <div className="grid grid-cols-[minmax(90px,auto)_1fr] gap-2.5 items-center">
              <div className="text-[var(--elaina-text-muted)]">气泡主语言</div>
              <select
                value={runtimeConfig.companion.display_primary_language || "zh"}
                onChange={(e) => onUpdateCompanion({ display_primary_language: e.target.value })}
                className={modelInputClass}
                title="气泡中主要显示的语言"
              >
                <option value="zh">中文</option>
                <option value="ja">日本語</option>
                <option value="en">English</option>
              </select>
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
              <select
                value={runtimeConfig.companion.display_subtitle_language || "ja"}
                onChange={(e) => onUpdateCompanion({ display_subtitle_language: e.target.value })}
                className={modelInputClass}
                disabled={!(runtimeConfig.companion.display_subtitle_enabled ?? true)}
                title="字幕显示的语言"
              >
                <option value="ja">日本語</option>
                <option value="zh">中文</option>
                <option value="en">English</option>
              </select>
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
              <select
                value={String(runtimeConfig.companion.tts_idle_unload_minutes ?? 10)}
                onChange={(e) => onUpdateCompanion({ tts_idle_unload_minutes: Number(e.target.value) })}
                className={modelInputClass}
                title="空闲多久后关闭语音引擎进程；引擎常驻时每个约占用数百 MB 到 1 GB 以上"
              >
                <option value="2">2 分钟（最省内存）</option>
                <option value="5">5 分钟</option>
                <option value="10">10 分钟（默认）</option>
                <option value="30">30 分钟（切换更快）</option>
                <option value="0">从不卸载（最省等待）</option>
              </select>
            </div>
          </div>

          <div className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/25 p-3.5 flex flex-col gap-3">
            <div className="text-xs font-bold text-[var(--elaina-text-main)] border-b border-[var(--elaina-border-glass)] pb-2">本地运行</div>
            <div className="grid grid-cols-[minmax(80px,auto)_1fr] gap-2.5 items-center">
              <div className="text-[var(--elaina-text-muted)]">闹钟铃声</div>
              <input value={runtimeConfig.companion.alarm_sound} onChange={(e) => onUpdateCompanion({ alarm_sound: e.target.value })} className={modelInputClass} placeholder="例如 小自恋的得意之声.wav" title="闹钟/提醒使用的音效文件名" />
              <div className="text-[var(--elaina-text-muted)]">会话 ID</div>
              <input value={runtimeConfig.companion.session_id} onChange={(e) => onUpdateCompanion({ session_id: e.target.value })} className={modelInputClass} placeholder="例如 default" title="记忆会话 ID，不同 ID 会分开保存对话上下文" />
              <div className="text-[var(--elaina-text-muted)]">看板娘清晰度</div>
              <select
                value={normalizeMascotRenderScale(runtimeConfig.companion.mascot_render_scale)}
                onChange={(e) => onUpdateCompanion({ mascot_render_scale: Number(e.target.value) })}
                className={modelInputClass}
                title="控制 Canvas 渲染分辨率上限；更高档位会增加显存与合成负载"
              >
                <option value={2}>清晰 (2.0x，默认)</option>
                <option value={2.5}>超清 (2.5x)</option>
                <option value={3}>极致 (3.0x)</option>
              </select>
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
              <div className="text-[var(--elaina-text-muted)]">窗口尺寸</div>
              <select value={runtimeConfig.companion.window_size || "850x650"} onChange={(e) => onUpdateCompanion({ window_size: e.target.value })} className={modelInputClass}>
                <option value="desktop_overlay">桌面画布</option>
                <option value="850x650">默认 (850 x 650)</option>
                <option value="800x600">小 (800 x 600)</option>
                <option value="900x675">中 (900 x 675)</option>
                <option value="1000x750">大 (1000 x 750)</option>
              </select>
              <div className="text-[var(--elaina-text-muted)]">Linux 模式</div>
              <select value={runtimeConfig.companion.linux_window_mode || "desktop_overlay"} onChange={(e) => onUpdateCompanion({ linux_window_mode: e.target.value })} className={modelInputClass}>
                <option value="desktop_overlay">桌面画布模式</option>
                <option value="normal_window">普通窗口模式</option>
                <option value="diagnostic_safe">安全诊断模式</option>
              </select>
            </div>
          </div>
          <NavigationEditor navigationProps={navigationProps} />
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
