import { isComposingKey, isDismissKey } from "../../Service/companionKeys";
import { Select } from "../ui/select";
import React from "react";
import { ProviderApiField } from "./ProviderApiField";
import { ProviderKeyPoolEditor } from "./ProviderKeyPoolEditor";
import { WitchGlyph, type WitchGlyphKind } from "./SettingsIcons";
import { providerApiInfo } from "../../Service/settings/providerApiTypes";
import { budgetErrors } from "../../Service/settings/budgetSettings";
import { SettingsBudgetPanel } from "./SettingsBudgetPanel";
import { ModelRouteSelect } from "./ModelRouteSelect";
import { isModelRouteEnabled, type ModelChoiceGroup } from "../../Service/settings/modelRoutePolicy";
import {
  INTERACTION_LANGUAGE_OPTIONS,
  NATIVE_TTS_PROVIDER,
  normalizeTtsProvider,
  normalizeMascotRenderScale,
  ttsProviderLookupKeys,
  type RuntimeConfig,
  type MemoryConfig,
  type ModelRoute,
  type ProviderConfig,
  type CompanionConfig,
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
  onActivateTtsProvider: (provider: string, model: string, language: string) => void;
  navigationProps: ReturnType<typeof useNavigationConfig>;
}

interface ProviderNameInputProps {
  name: string;
  onRename: (oldName: string, newName: string) => void;
}

const routeGroups: {
  id: "lumos" | "perception" | "image" | "voice";
  title: string;
  subtitle: string;
  accentBar: string;
  routes: [RouteKey, string, string][];
}[] = [
  {
    id: "lumos",
    title: "Lumos 模型分工",
    subtitle: "按职能分配模型；未指定的职能自动跟随主推理核心。",
    accentBar: "border-l-[#38487E]",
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
    title: "感知模型",
    subtitle: "把屏幕、相机与语音转成可理解的上下文。",
    accentBar: "border-l-[#4F6FA8]",
    routes: [
      ["vision_primary", "视觉观测", "桌面、相机和图片理解使用的多模态模型。"],
      ["asr_primary", "语音听写", "把你的声音转写成可进入对话的文本。"],
    ],
  },
  {
    id: "image",
    title: "绘图模型",
    subtitle: "在对话中请伊蕾娜作画，作品会保存到旅途世界。",
    accentBar: "border-l-[#9B5A76]",
    routes: [["image_primary", "图片生成", "选择支持通用图片生成接口的模型，也可以不启用。"]],
  },
  {
    id: "voice",
    title: "语音合成",
    subtitle: "决定 Elaina 用哪一种声音回应你。",
    accentBar: "border-l-[#B08A4E]",
    routes: [["tts_primary", "语音合成", "把日语或双语文本炼成角色语音。"]],
  },
];

const ROUTE_GLYPHS: Partial<Record<RouteKey, WitchGlyphKind>> = {
  reason_primary: "brooch",
  agent_primary: "broom",
  memory_primary: "book",
  narrative_primary: "quill",
  reason_backup: "shield",
  vision_primary: "eye",
  asr_primary: "mic",
  image_primary: "hat",
  tts_primary: "bell",
};

/** Latency and cost are attributes of a role, shown next to it. */
const ROLE_TRAITS: Partial<Record<RouteKey, { label: string; live: boolean; hint: string }>> = {
  reason_primary: { label: "在线 · 影响回复速度", live: true, hint: "每次回复都会等待这个模型。" },
  agent_primary: { label: "在线 · 影响回复速度", live: true, hint: "需要工具的回合会先等待它完成规划。" },
  memory_primary: { label: "后台 · 可选经济模型", live: false, hint: "在回复之后运行，不影响回复速度；需要稳定输出 JSON。" },
  narrative_primary: { label: "后台 · 看重文笔", live: false, hint: "在启动整理或写日记时运行，不影响回复速度。" },
};

const modelInputClass =
  "min-w-0 w-full px-3 py-2 rounded-lg bg-[#FDFBF6] border border-[#C5A265]/46 text-[#2F2722] placeholder:text-[#9A8B7C] text-xs focus:outline-none focus:border-[#38487E]/62 focus:ring-1 focus:ring-[#38487E]/28";

const routeStatusLabel = (route?: ModelRoute) => {
  if (!route?.provider || !route?.model) return "未配置";
  return "已配置";
};

const routeStatusClass = (route?: ModelRoute) => {
  if (!route?.provider || !route?.model) return "border-[#A13E4C]/38 bg-[#A13E4C]/10 text-[#8E2F3D]";
  return "border-[#4A8064]/38 bg-[#4A8064]/10 text-[#2E5E46]";
};

// ── Model catalog presentation helpers ──────────────────────────────

const CATALOG_STATUS_LABEL: Record<ModelCatalogStatus, string> = {
  never: "未同步",
  ok: "已同步",
  stale: "同步失败·保留上次",
  error: "同步失败",
};

const catalogStatusClass = (status: ModelCatalogStatus) => {
  if (status === "ok") return "border-[#4A8064]/38 bg-[#4A8064]/10 text-[#2E5E46]";
  if (status === "stale") return "border-[#B08A4E]/44 bg-[#C5A265]/14 text-[#7A5926]";
  if (status === "error") return "border-[#A13E4C]/38 bg-[#A13E4C]/10 text-[#8E2F3D]";
  return "border-[#C5A265]/34 bg-[#EFE7D6] text-[#6F6256]";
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
      className="min-w-0 font-semibold text-[#2B231E] text-sm px-2.5 py-1 rounded-lg bg-[#FDFBF6] border border-[#C5A265]/46 focus:outline-none focus:border-[#38487E]/62 focus:ring-1 focus:ring-[#38487E]/28"
    />
  );
};

interface FallbackNumberInputProps {
  value: number;
  min: number;
  max?: number;
  step?: number;
  fallback: number;
  integer?: boolean;
  title?: string;
  className?: string;
  onCommit: (next: number) => void;
}

const FallbackNumberInput: React.FC<FallbackNumberInputProps> = ({
  value,
  min,
  max,
  step,
  fallback,
  integer = true,
  title,
  className,
  onCommit,
}) => {
  const clamp = (n: number) => {
    const normalized = integer ? Math.round(n) : n;
    const boundedLow = Math.max(min, normalized);
    return max !== undefined ? Math.min(max, boundedLow) : boundedLow;
  };
  const [draft, setDraft] = React.useState(() => String(value));
  const focusedRef = React.useRef(false);

  React.useEffect(() => {
    if (!focusedRef.current) {
      setDraft(String(value));
    }
  }, [value]);

  const commitDraft = (raw: string) => {
    const trimmed = raw.trim();
    const parsed = trimmed === "" ? NaN : Number(trimmed);
    const next = Number.isFinite(parsed)
      ? clamp(parsed)
      : Number.isFinite(value)
        ? clamp(value)
        : clamp(fallback);
    setDraft(String(next));
    if (next !== value) {
      onCommit(next);
    }
  };

  return (
    <input
      type="number"
      min={min}
      max={max}
      step={step}
      value={draft}
      title={title}
      onFocus={() => {
        focusedRef.current = true;
      }}
      onChange={(event) => {
        const raw = event.target.value;
        setDraft(raw);
        const trimmed = raw.trim();
        if (trimmed === "") return;
        const parsed = Number(trimmed);
        if (!Number.isFinite(parsed)) return;
        const normalized = integer ? Math.round(parsed) : parsed;
        if (integer && normalized !== parsed) return;
        if (normalized >= min && (max === undefined || normalized <= max) && normalized !== value) {
          onCommit(normalized);
        }
      }}
      onBlur={(event) => {
        focusedRef.current = false;
        commitDraft(event.target.value);
      }}
      onKeyDown={(event) => {
        if (isComposingKey(event.nativeEvent) || event.keyCode === 229) return;
        if (event.key === "Enter" && !event.repeat) {
          event.preventDefault();
          event.currentTarget.blur();
        }
      }}
      className={className}
    />
  );
};

const ManualModelEntry: React.FC<{ provider: string; onCommit: (provider: string, model: string) => void }> = ({ provider, onCommit }) => {
  const [model, setModel] = React.useState("");
  const submit = () => {
    const trimmed = model.trim();
    if (!trimmed) return;
    onCommit(provider, trimmed);
    setModel("");
  };
  return (
    <details className="mt-2.5 text-xs">
      <summary className="cursor-pointer select-none text-[#7A5E38] hover:text-[#38487E] transition-colors font-medium">手动添加模型</summary>
      <div className="mt-2 flex gap-2">
        <input
          aria-label={`${provider} 手动模型 ID`}
          value={model}
          onChange={(event) => setModel(event.target.value)}
          onKeyDown={(event) => {
            if (event.nativeEvent.isComposing || event.keyCode === 229) return;
            if (event.key === "Enter" && !event.repeat) {
              event.preventDefault();
              submit();
            }
          }}
          className={modelInputClass}
          placeholder="输入接口支持的模型 ID"
        />
        <button
          type="button"
          disabled={!model.trim()}
          onClick={submit}
          className="shrink-0 rounded-lg border border-[#C5A265]/50 bg-[#EFE7D6] px-3 text-[#3C312A] font-medium hover:bg-[#E6DAC4] disabled:opacity-40 cursor-pointer"
        >
          添加到列表
        </button>
      </div>
    </details>
  );
};

const ProviderModelList: React.FC<{
  models: ModelCatalogProvider["models"];
  enabledModels?: string[];
  onChangeEnabledModels: (next: string[]) => void;
}> = ({ models, enabledModels, onChangeEnabledModels }) => {
  const [query, setQuery] = React.useState("");
  const [capFilter, setCapFilter] = React.useState<"all" | "text" | "vision" | "image">("all");

  const cleanedEnabled = React.useMemo(
    () => Array.from(new Set((enabledModels ?? []).map((id) => id.trim()).filter(Boolean))),
    [enabledModels],
  );
  const isAllowlistMode = cleanedEnabled.length > 0;
  const enabledSet = React.useMemo(() => new Set(cleanedEnabled), [cleanedEnabled]);

  const trimmed = query.trim().toLowerCase();
  const filtered = React.useMemo(() => {
    return models.filter((model) => {
      if (trimmed && !model.id.toLowerCase().includes(trimmed)) return false;
      if (capFilter === "text") return model.capabilities.includes("capability.text_generation");
      if (capFilter === "vision") return model.capabilities.includes("capability.vision_analysis");
      if (capFilter === "image") return model.capabilities.includes("capability.image_generation");
      return true;
    });
  }, [models, trimmed, capFilter]);

  const activeInCatalogCount = React.useMemo(
    () => (isAllowlistMode ? models.filter((m) => enabledSet.has(m.id)).length : models.length),
    [isAllowlistMode, models, enabledSet],
  );

  const staleAllowlistIds = React.useMemo(() => {
    if (!isAllowlistMode) return [];
    const catalogIds = new Set(models.map((m) => m.id));
    return cleanedEnabled.filter((id) => !catalogIds.has(id));
  }, [isAllowlistMode, models, cleanedEnabled]);

  const toggleModel = (modelId: string) => {
    if (!isAllowlistMode) {
      // Transition cleanly from "all enabled" into curated mode with the clicked model selected.
      onChangeEnabledModels([modelId]);
      return;
    }
    if (enabledSet.has(modelId)) {
      const next = cleanedEnabled.filter((id) => id !== modelId);
      onChangeEnabledModels(next);
    } else {
      onChangeEnabledModels([...cleanedEnabled, modelId]);
    }
  };

  const applyOnlyFiltered = () => {
    const ids = filtered.map((m) => m.id);
    if (ids.length === 0) return;
    onChangeEnabledModels(ids);
  };

  const addFiltered = () => {
    const merged = Array.from(new Set([...cleanedEnabled, ...filtered.map((m) => m.id)]));
    onChangeEnabledModels(merged);
  };

  const removeFiltered = () => {
    if (!isAllowlistMode) return;
    const removeSet = new Set(filtered.map((m) => m.id));
    onChangeEnabledModels(cleanedEnabled.filter((id) => !removeSet.has(id)));
  };

  return (
    <details className="mt-2.5 text-xs">
      <summary className="flex flex-wrap items-center gap-2 cursor-pointer select-none text-[#38487E] hover:text-[#26335E] transition-colors font-medium">
        <span>
          {isAllowlistMode
            ? `管理接入模型（已精选 ${activeInCatalogCount} / ${models.length} 个）`
            : `管理接入模型（全部接入 · 共 ${models.length} 个）`}
        </span>
        <span
          className={`rounded-full border px-2 py-[0.5px] text-[10px] font-semibold ${
            isAllowlistMode
              ? "border-[#9E3B49]/45 bg-[#F6E3DF] text-[#7D2B37]"
              : "border-[#C5A265]/40 bg-[#F4ECE0] text-[#7A5E38]"
          }`}
        >
          {isAllowlistMode ? "精选白名单" : "全部可见"}
        </span>
      </summary>

      <div className="mt-2.5 flex flex-col gap-2 rounded-lg border border-[#C5A265]/32 bg-[#FAF5E9]/85 p-2.5">
        <div className="flex flex-wrap items-center justify-between gap-2 text-[10.5px] text-[#6F6256]">
          <span>
            {isAllowlistMode
              ? "仅已勾选的模型会显示在模型分工、冒险谭切换器与藏书阁中。"
              : "点击下方任意模型即可切换为「精选白名单」仅接入您勾选的模型；也可搜索后一键「仅接入筛选结果」。"}
          </span>
          {isAllowlistMode && (
            <button
              type="button"
              onClick={() => onChangeEnabledModels([])}
              className="shrink-0 rounded-md border border-[#C5A265]/48 bg-[#FBF7EE] px-2 py-0.5 text-[10.5px] font-medium text-[#5C4B3B] hover:border-[#38487E]/50 hover:text-[#38487E] cursor-pointer"
            >
              恢复全部接入
            </button>
          )}
        </div>

        {/* Search + Capability Filter */}
        <div className="flex flex-wrap items-center gap-1.5">
          <input
            type="search"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder={`筛选这 ${models.length} 个模型（如 claude / gemini / deepseek）…`}
            className={`${modelInputClass} flex-1 min-w-[180px]`}
          />
          <div className="flex items-center gap-1 text-[10.5px]">
            {(
              [
                ["all", "全部"],
                ["text", "文本"],
                ["vision", "视觉"],
                ["image", "绘图"],
              ] as const
            ).map(([k, lbl]) => (
              <button
                key={k}
                type="button"
                onClick={() => setCapFilter(k)}
                className={`rounded-md border px-2 py-1 transition-colors cursor-pointer ${
                  capFilter === k
                    ? "border-[#38487E]/60 bg-[#E6ECF8] font-semibold text-[#2E3F73]"
                    : "border-[#C5A265]/36 bg-[#FBF7EE] text-[#6F6256] hover:border-[#A88652]"
                }`}
              >
                {lbl}
              </button>
            ))}
          </div>
        </div>

        {/* Batch Curation Bar */}
        {filtered.length > 0 && (
          <div className="flex flex-wrap items-center gap-1.5 text-[10.5px]">
            <button
              type="button"
              onClick={applyOnlyFiltered}
              className="rounded-md border border-[#9E3B49]/45 bg-[#F6E3DF]/85 px-2 py-0.5 font-medium text-[#7D2B37] hover:bg-[#F2D5CF] cursor-pointer"
              title="将接入白名单设为当前筛选出的全部模型"
            >
              仅接入筛选结果 ({filtered.length})
            </button>
            {isAllowlistMode && (
              <>
                <button
                  type="button"
                  onClick={addFiltered}
                  className="rounded-md border border-[#C5A265]/45 bg-[#FBF7EE] px-2 py-0.5 text-[#4E3E30] hover:border-[#38487E]/50 cursor-pointer"
                >
                  + 勾选当前筛选
                </button>
                <button
                  type="button"
                  onClick={removeFiltered}
                  className="rounded-md border border-[#C5A265]/45 bg-[#FBF7EE] px-2 py-0.5 text-[#7A6652] hover:border-[#9E3B49]/50 hover:text-[#7D2B37] cursor-pointer"
                >
                  − 取消当前筛选
                </button>
              </>
            )}
          </div>
        )}

        {/* Stale / custom allowlist entries not returned in current catalog */}
        {staleAllowlistIds.length > 0 && (
          <div className="flex flex-wrap items-center gap-1 border-t border-[#C5A265]/22 pt-1.5 text-[10.5px]">
            <span className="text-[#8E6F42]">已勾选但接口暂未返回：</span>
            {staleAllowlistIds.map((id) => (
              <button
                key={id}
                type="button"
                onClick={() => toggleModel(id)}
                title="点击移出白名单"
                className="inline-flex items-center gap-1 rounded-md border border-[#B08A4E]/45 bg-[#F7EBD5] px-1.5 py-0.5 font-mono text-[10.5px] text-[#7A5926] hover:border-[#9E3B49] cursor-pointer"
              >
                <span>{id}</span>
                <span>×</span>
              </button>
            ))}
          </div>
        )}

        {/* Clickable Model Checklist */}
        <div className="max-h-60 overflow-y-auto flex flex-wrap gap-1.5 pr-1">
          {filtered.map((model) => {
            const checked = !isAllowlistMode || enabledSet.has(model.id);
            const hasVision = model.capabilities.includes("capability.vision_analysis");
            const hasImage = model.capabilities.includes("capability.image_generation");
            return (
              <button
                key={model.id}
                type="button"
                onClick={() => toggleModel(model.id)}
                className={`inline-flex items-center gap-1.5 rounded-md border px-2 py-1 text-left text-[11px] transition-colors cursor-pointer break-all ${
                  isAllowlistMode && checked
                    ? "border-[#38487E]/60 bg-[#EAEFF9] font-medium text-[#243463]"
                    : checked
                      ? "border-[#C5A265]/36 bg-[#FBF7EE] text-[#3C312A] hover:border-[#38487E]/50"
                      : "border-[#C5A265]/25 bg-[#F2EBE0]/65 text-[#8F8070] hover:border-[#38487E]/45 hover:text-[#3C312A]"
                }`}
              >
                <span
                  aria-hidden="true"
                  className={`inline-flex h-3.5 w-3.5 shrink-0 items-center justify-center rounded-[3px] border text-[9px] leading-none ${
                    isAllowlistMode && checked
                      ? "border-[#38487E] bg-[#38487E] text-[#FBF7EE]"
                      : checked
                        ? "border-[#B08A4E]/60 bg-[#F4ECE0] text-[#7A5E38]"
                        : "border-[#C5A265]/45 bg-[#FDFBF6] text-transparent"
                  }`}
                >
                  ✓
                </span>
                <span className="font-mono text-[10.5px]">{model.id}</span>
                {hasVision && (
                  <span className="rounded bg-[#E5EAF5] px-1 text-[9.5px] text-[#38487E]">视觉</span>
                )}
                {hasImage && (
                  <span className="rounded bg-[#F4E3E9] px-1 text-[9.5px] text-[#8E3552]">绘图</span>
                )}
                {model.source === "manual" && (
                  <span className="rounded bg-[#EFE5D1] px-1 text-[9.5px] text-[#7A5E38]">手动</span>
                )}
              </button>
            );
          })}
          {filtered.length === 0 && (
            <span className="text-[11px] text-[#8A7B6D]">没有匹配的模型 ID</span>
          )}
        </div>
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
  syncing: boolean;
  onSync: () => void;
  onUpdateRoute: (key: RouteKey, patch: Partial<ModelRoute>) => void;
  runtimeConfig: RuntimeConfig | null;
  ttsProviderMatrix: TtsProviderMatrixEntry[];
  onActivateTtsProvider: (provider: string, model: string, language: string) => void;
  ttsBusy?: boolean;
  voiceLanguage?: string;
  onVoiceLanguageChange?: (language: string) => void;
  isActiveTtsRoute?: boolean;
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
  syncing,
  onSync,
  onUpdateRoute,
  runtimeConfig,
  ttsProviderMatrix,
  onActivateTtsProvider,
  ttsBusy = false,
  voiceLanguage,
  onVoiceLanguageChange,
  isActiveTtsRoute = false,
  isPrimaryHero = false,
}) => {
  const providerCap = ttsProviderMatrix.find(
    (entry) => normalizeTtsProvider(entry.capability.id) === normalizeTtsProvider(route.provider)
  )?.capability;
  const isNativeOnnx = routeKey === "tts_primary" && normalizeTtsProvider(route.provider) === NATIVE_TTS_PROVIDER;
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
      localWeights={isNativeOnnx}
      disabled={ttsBusy}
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
    <span className={`flex-shrink-0 rounded-full border px-2 py-0.5 text-[10px] font-semibold ${
      routeKey === "tts_primary" && isActiveTtsRoute
        ? "border-[#4A8064]/38 bg-[#4A8064]/10 text-[#2E5E46]"
        : optional && !isModelRouteEnabled(route)
        ? "border-[#C5A265]/32 bg-[#EFE7D6] text-[#6F6256]"
        : routeStatusClass(route)
    }`}>
      {routeKey === "tts_primary" ? (isActiveTtsRoute ? "当前路由" : "待应用") : (optional && !isModelRouteEnabled(route) ? (followsChat ? "跟随主模型" : "未启用") : routeStatusLabel(route))}
    </span>
  );

  const cardShellClass = isPrimaryHero
    ? "rounded-xl border border-[#C5A265]/58 border-l-[3px] border-l-[#38487E] bg-[#FDFBF6] p-4 shadow-[0_2px_10px_rgba(72,54,34,0.06)]"
    : routeKey === "tts_primary"
    ? "rounded-xl border border-[#C5A265]/42 border-l-[3px] border-l-[#B08A4E] bg-[#FBF7EE] p-3.5"
    : "rounded-xl border border-[#C5A265]/32 bg-[#FBF7EE]/92 p-3.5 hover:border-[#B08A4E]/58 transition-colors";

  const glyphKind = ROUTE_GLYPHS[routeKey] ?? "wand";

  return (
    <article className={cardShellClass}>
      <div className="mb-2.5 flex items-start justify-between gap-3">
        <div className="flex items-start gap-2.5 min-w-0">
          <span
            className={`mt-0.5 grid shrink-0 place-items-center rounded-full border ${
              isPrimaryHero
                ? "h-8 w-8 border-[#38487E] bg-[#38487E] text-[#FBF7EE]"
                : "h-7 w-7 border-[#C5A265]/46 bg-[#F4ECE0] text-[#7A5E38]"
            }`}
          >
            <WitchGlyph kind={glyphKind} className={isPrimaryHero ? "h-4 w-4" : "h-3.5 w-3.5"} accent={isPrimaryHero ? "#DFC086" : "#38487E"} />
          </span>
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-1.5">
              {isPrimaryHero && (
                <span className="rounded-md bg-[#38487E]/10 border border-[#38487E]/30 px-1.5 py-px text-[9.5px] font-semibold tracking-wider text-[#2C3A6B]">
                  核心主脑
                </span>
              )}
              <span
                style={{ fontFamily: "var(--font-display)" }}
                className={isPrimaryHero ? "text-[15px] font-semibold text-[#26201B]" : "text-[13.5px] font-semibold text-[#2F2722]"}
              >
                {label}
              </span>
              {roleTrait && (
                <span
                  className={`rounded-full border px-2 py-px text-[9.5px] font-medium ${
                    roleTrait.live
                      ? "border-[#B08A4E]/40 bg-[#C5A265]/12 text-[#7A5926]"
                      : "border-[#38487E]/26 bg-[#38487E]/08 text-[#38487E]"
                  }`}
                  title={roleTrait.hint}
                >
                  {roleTrait.label}
                </span>
              )}
            </div>
            <div className="mt-0.5 text-[11px] leading-relaxed text-[#6F6256]">{description}</div>
          </div>
        </div>
        <div className="flex flex-shrink-0 items-center gap-1.5">
          {routeKey !== "tts_primary" && (
            <button
              type="button"
              onClick={onSync}
              disabled={syncing}
              title="刷新所有提供商的模型选项"
              className="rounded-full border border-[#C5A265]/48 bg-[#F4ECE0] px-2.5 py-0.5 text-[10px] font-medium text-[#5C4932] transition-colors hover:bg-[#EAE0CE] hover:text-[#26201B] disabled:cursor-not-allowed disabled:opacity-45 cursor-pointer"
            >
              {syncing ? "刷新中" : "刷新模型"}
            </button>
          )}
          {statusBadge}
        </div>
      </div>
      <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
        {modelSelect}
        {routeKey === "tts_primary" && (
          <label className="col-span-full min-w-0 mt-1 block">
            <span className="mb-1 block text-[10.5px] font-semibold tracking-[0.06em] text-[#7A5E38]">
              语音语言
            </span>
            <Select
              name={`${routeKey}_voice_language`}
              value={voiceLanguage || runtimeConfig?.companion.tts_speech_language || "ja"}
              disabled={ttsBusy}
              onChange={(language) => onVoiceLanguageChange?.(language)}
              className={modelInputClass}
              options={(providerCap?.normal_ui_languages ?? (isNativeOnnx ? ["ja"] : ["ja", "zh", "en"])).map((lang) => ({ value: lang, label: LANGUAGE_LABELS[lang] || lang }))}
            />
          </label>
        )}
        {routeKey === "tts_primary" && (
          <div className="col-span-full flex justify-end mt-2">
            <button
              type="button"
              onClick={() => onActivateTtsProvider(route.provider, route.model || "default", voiceLanguage || "ja")}
              disabled={ttsBusy || !route.provider}
              className="px-4 py-1.5 rounded-lg border text-xs font-semibold transition-all disabled:cursor-not-allowed disabled:opacity-55 bg-[#38487E] text-[#FBF7EE] border-[#2C3966] hover:bg-[#2E3C6B] cursor-pointer"
            >
              {ttsBusy ? "保存中…" : (isActiveTtsRoute ? "已应用" : "应用语音路由")}
            </button>
          </div>
        )}
      </div>
    </article>
  );
};

export const SettingsTabGeneral: React.FC<SettingsTabGeneralProps> = ({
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
  onActivateTtsProvider,
  navigationProps,
}) => {
  const [modelsView, setModelsView] = React.useState<"routes" | "providers">("routes");
  const [preferenceView, setPreferenceView] = React.useState<"budgets" | "interaction" | "window">("budgets");
  const [ttsDraft, setTtsDraft] = React.useState<ModelRoute>({
    provider: runtimeConfig?.tts_primary.provider ?? NATIVE_TTS_PROVIDER,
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
        model: patch.model ?? (providerChanged ? "default" : current.model),
      };
    });
  };

  const providerHealthBorder = (status: ModelCatalogStatus) => {
    if (status === "ok") return "border-l-[#4A8064]";
    if (status === "stale") return "border-l-[#B08A4E]";
    if (status === "error") return "border-l-[#A13E4C]";
    return "border-l-[#C5A265]/65";
  };

  if (settingsTab !== "models" && settingsTab !== "preferences") {
    return null;
  }

  return (
    <>
      {settingsTab === "models" && (
        <div className="flex flex-col gap-4 text-xs mb-4">
          {/* ── Clean 2-tab segmented bar ── */}
          <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[#C5A265]/38 bg-[#F3ECE0]/92 p-1.5">
            <div className="grid grid-cols-2 gap-1.5 flex-1 min-w-[240px]" role="tablist" aria-label="魔力回路分区">
              <button
                type="button"
                role="tab"
                aria-selected={modelsView === "routes"}
                onClick={() => setModelsView("routes")}
                className={`rounded-lg border px-3.5 py-2 text-xs font-semibold transition-all cursor-pointer ${
                  modelsView === "routes"
                    ? "border-[#C5A265]/58 bg-[#FDFBF6] text-[#2B3766] shadow-[0_1px_4px_rgba(72,54,34,0.08)]"
                    : "border-transparent bg-transparent text-[#6F6256] hover:bg-[#F9F4E8]/70 hover:text-[#2F2722]"
                }`}
              >
                模型用途与路由
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={modelsView === "providers"}
                onClick={() => setModelsView("providers")}
                className={`rounded-lg border px-3.5 py-2 text-xs font-semibold transition-all cursor-pointer ${
                  modelsView === "providers"
                    ? "border-[#C5A265]/58 bg-[#FDFBF6] text-[#2B3766] shadow-[0_1px_4px_rgba(72,54,34,0.08)]"
                    : "border-transparent bg-transparent text-[#6F6256] hover:bg-[#F9F4E8]/70 hover:text-[#2F2722]"
                }`}
              >
                接口与密钥 ({configuredProviderNames.length})
              </button>
            </div>
            <div className="flex items-center gap-2 pr-1">
              <span className="hidden sm:inline text-[11px] text-[#7D6E5F]">
                {catalogLoading
                  ? "正在读取目录…"
                  : `${syncedProviderCount}/${configuredProviderNames.length} 已同步 · ${catalogModelCount} 个模型`}
              </span>
              <button
                type="button"
                onClick={onSyncAllProviders}
                disabled={syncingAll || Object.values(syncingState).some(Boolean) || configuredProviderNames.length === 0}
                title="按当前填写的连接配置刷新全部模型列表"
                className="rounded-lg border border-[#C5A265]/52 bg-[#FDFBF6] px-3 py-1.5 text-[11px] font-semibold text-[#38487E] transition-colors hover:bg-[#EFE7D6] disabled:cursor-not-allowed disabled:opacity-45 cursor-pointer"
              >
                {syncingAll ? "刷新中…" : "刷新全部模型"}
              </button>
            </div>
          </div>

          {/* ── Tab 1: Model Routing & Role Assignment ── */}
          <div role="tabpanel" className={modelsView === "routes" ? "flex flex-col gap-4" : "hidden"}>
            {runtimeConfig ? (
              <>
                {routeGroups.map((group) => {
                  const renderRouteCard = ([key, label, description]: [RouteKey, string, string]) => {
                    const route = key === "tts_primary" ? ttsDraft : (runtimeConfig[key] ?? { provider: "", model: "" });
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
                        syncing={syncingAll || Object.values(syncingState).some(Boolean)}
                        onSync={onSyncAllProviders}
                        onUpdateRoute={key === "tts_primary" ? updateTtsDraft : onUpdateRoute}
                        runtimeConfig={runtimeConfig}
                        ttsProviderMatrix={ttsProviderMatrix}
                        onActivateTtsProvider={onActivateTtsProvider}
                        ttsBusy={ttsServiceBusy}
                        voiceLanguage={key === "tts_primary" ? ttsDraftLanguage : undefined}
                        onVoiceLanguageChange={key === "tts_primary" ? setTtsDraftLanguage : undefined}
                        isActiveTtsRoute={isActiveTtsRoute}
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
                      className={`overflow-hidden rounded-xl border border-[#C5A265]/36 border-l-[3px] ${group.accentBar} bg-[#FBF7EE]/88 shadow-[0_2px_8px_rgba(72,54,34,0.04)]`}
                    >
                      <div className="border-b border-[#C5A265]/24 bg-[#F4ECE0]/72 px-4 py-2.5 flex items-baseline justify-between gap-3 flex-wrap">
                        <h4
                          style={{ fontFamily: "var(--font-display)" }}
                          className="m-0 text-[14.5px] font-semibold tracking-[0.06em] text-[#2F2722]"
                        >
                          {group.title}
                        </h4>
                        <span className="text-[11px] text-[#7D6E5F]">{group.subtitle}</span>
                      </div>

                      <div className="flex flex-col gap-3 p-3.5">
                        {group.id === "lumos" ? (
                          <>
                            {primaryLumos.map(renderRouteCard)}
                            <details
                              open={secondaryLumos.some(([key]) => isModelRouteEnabled(runtimeConfig[key]))}
                              className="rounded-xl border border-[#C5A265]/30 bg-[#F4ECE0]/55 px-3 py-2.5"
                            >
                              <summary className="flex cursor-pointer list-none items-center justify-between gap-2 text-[11px] font-semibold text-[#7A5E38]">
                                <span>可选职能分流（备用 / 工具 / 记忆 / 叙事）</span>
                                <span className="text-[10.5px] font-normal text-[#8A7B6D]">
                                  未指定时自动跟随主推理核心
                                </span>
                              </summary>
                              <div className="mt-3 grid grid-cols-1 lg:grid-cols-2 gap-2.5">
                                {secondaryLumos.map(renderRouteCard)}
                              </div>
                            </details>
                          </>
                        ) : group.id === "perception" || group.id === "image" ? (
                          <details
                            open={group.routes.some(([key]) => isModelRouteEnabled(runtimeConfig[key]))}
                            className="rounded-xl border border-[#C5A265]/26 bg-[#F4ECE0]/45 px-3 py-2"
                          >
                            <summary className="flex cursor-pointer list-none items-center justify-between gap-2 text-[11px] font-semibold text-[#6F6256] hover:text-[#38487E]">
                              <span>
                                {group.routes.some(([key]) => isModelRouteEnabled(runtimeConfig[key]))
                                  ? "已配置可选扩展模型（点击收起）"
                                  : "默认不启用，点击展开按需配置"}
                              </span>
                              <span className="text-[10px] font-normal opacity-80">
                                {group.routes.length} 项
                              </span>
                            </summary>
                            <div className={`mt-3 ${group.id === "perception" ? "grid grid-cols-1 lg:grid-cols-2 gap-2.5" : "flex flex-col gap-2.5"}`}>
                              {group.routes.map(renderRouteCard)}
                            </div>
                          </details>
                        ) : (
                          group.routes.map(renderRouteCard)
                        )}
                      </div>
                    </section>
                  );
                })}
              </>
            ) : (
              <div className="rounded-xl border border-[#C5A265]/34 bg-[#FBF7EE]/70 px-4 py-8 text-center text-[#7D6E5F] text-xs">
                还没有载入运行时配置。
              </div>
            )}
          </div>

          {/* ── Tab 2: API Providers & Keys ── */}
          <div id="models-section-providers" role="tabpanel" className={modelsView === "providers" ? "flex flex-col gap-3.5 text-sm" : "hidden"}>
            <div className="flex flex-wrap justify-between items-center gap-2 rounded-xl border border-[#C5A265]/38 bg-[#FBF7EE]/92 px-4 py-3">
              <div>
                <h3
                  style={{ fontFamily: "var(--font-display)" }}
                  className="m-0 text-[15px] font-semibold tracking-[0.06em] text-[#2F2722]"
                >
                  连接与模型列表
                </h3>
                <div className="mt-0.5 text-[11px] text-[#7D6E5F]">
                  修改后自动保存；最近同步：{formatSyncTime(latestSync)}
                </div>
              </div>
              <button
                type="button"
                onClick={onAddProvider}
                disabled={!runtimeConfig}
                className="px-3.5 py-1.5 text-xs font-semibold text-[#FBF7EE] bg-[#38487E] hover:bg-[#2F3D6E] border border-[#2C3966] disabled:opacity-40 rounded-lg transition-all cursor-pointer"
              >
                + 添加提供商
              </button>
            </div>

            {runtimeConfig &&
              Object.entries(runtimeConfig.providers).map(([name, provider]) => {
                const entry = catalogEntryFor(name);
                const status: ModelCatalogStatus = entry?.status ?? "never";
                return (
                <div
                  key={name}
                  className={`rounded-[4px] border border-[#C5A265]/46 border-l-[3px] ${providerHealthBorder(status)} bg-gradient-to-b from-[#FCF8EE] to-[#F5EDDC] p-4 shadow-[inset_0_1px_0_rgba(255,253,248,0.85),0_2px_8px_rgba(72,54,34,0.05)]`}
                >
                  <div className="mb-3 flex items-start justify-between gap-3 border-b border-[#DECBA8]/70 pb-2.5">
                    <div className="flex min-w-0 flex-col gap-1">
                      <ProviderNameInput name={name} onRename={onRenameProvider} />
                      <span className="text-[10.5px] text-[#7D6E5F] truncate">
                        {entry
                          ? provider.enabled_models && provider.enabled_models.length > 0
                            ? `已接入 ${provider.enabled_models.length} / ${entry.models.length} 个模型 · ${formatSyncTime(entry.fetched_at)}`
                            : `${entry.models.length} 个模型 · ${formatSyncTime(entry.fetched_at)}`
                          : "尚未同步模型列表"}
                      </span>
                    </div>
                    <div className="flex flex-shrink-0 items-center gap-2 flex-wrap justify-end text-[10px]">
                      <span className="rounded-[2px] border border-[#C5A265]/45 bg-[#F4ECE0]/85 px-2 py-0.5 font-medium tracking-[0.04em] text-[#5C4E42]">
                        {providerApiInfo(provider.api_type).label}
                      </span>
                      <span className={`rounded-[2px] border px-2 py-0.5 font-semibold tracking-[0.04em] ${catalogStatusClass(status)}`}>
                        {CATALOG_STATUS_LABEL[status]}
                      </span>
                    </div>
                  </div>

                  <ProviderApiField value={provider.api_type} onChange={(api_type) => onUpdateProvider(name, { api_type })} />
                  <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                    <label className="min-w-0">
                      <span className="mb-1.5 block text-[11px] font-semibold tracking-[0.04em] text-[#7A5E38]">
                        接口地址
                      </span>
                      <input
                        value={provider.base_url}
                        onChange={(e) => onUpdateProvider(name, { base_url: e.target.value })}
                        className={modelInputClass}
                        placeholder={
                          provider.api_type === "vertex_ai"
                            ? "Express: https://aiplatform.googleapis.com/v1/publishers/google 或 GCP projects/{id}/locations/global"
                            : "例如 https://api.deepseek.com 或 http://127.0.0.1:1234/v1"
                        }
                        title="接口地址 Base URL；接口类型改变后请核对地址"
                      />
                    </label>
                    <label className="min-w-0">
                      <span className="mb-1.5 block text-[11px] font-semibold tracking-[0.04em] text-[#7A5E38]">
                        {provider.api_type === "vertex_ai" ? "主密钥 / 凭证" : "主密钥"}
                      </span>
                      <input
                        type="password"
                        autoComplete="off"
                        value={provider.api_key}
                        onChange={(e) => onUpdateProvider(name, { api_key: e.target.value })}
                        className={modelInputClass}
                        placeholder={
                          provider.api_type === "vertex_ai"
                            ? "AQ.… / ya29.… / Service Account JSON 或 .json 路径"
                            : "例如 sk-...；本地服务可填 lm-studio"
                        }
                        title={
                          provider.api_type === "vertex_ai"
                            ? "支持 Vertex Express API Key（AQ.…）、OAuth Bearer（ya29.…）或粘贴 Service Account JSON / 填写本地 .json 文件路径（自动换取并续期）"
                            : "API Key；本地服务可填占位值"
                        }
                      />
                    </label>
                  </div>

                  <ProviderKeyPoolEditor
                    apiType={provider.api_type}
                    primaryKey={provider.api_key}
                    extraKeys={provider.api_keys}
                    strategy={provider.api_key_strategy}
                    autoPruneExhausted={Boolean(provider.auto_prune_exhausted_keys)}
                    inputClassName={modelInputClass}
                    variant="parchment"
                    onChangePrimaryKey={(api_key) => onUpdateProvider(name, { api_key })}
                    onChangeExtraKeys={(api_keys) => onUpdateProvider(name, { api_keys })}
                    onChangeStrategy={(api_key_strategy) =>
                      onUpdateProvider(name, { api_key_strategy })
                    }
                    onChangeAutoPruneExhausted={(auto_prune_exhausted_keys) =>
                      onUpdateProvider(name, { auto_prune_exhausted_keys })
                    }
                  />

                  <div className="mt-3 flex flex-wrap items-center gap-2">
                    <button
                      type="button"
                      onClick={() => onSyncProvider(name)}
                      disabled={syncingAll || Boolean(syncingState[name]) || !provider.base_url.trim()}
                      title="按当前地址和密钥刷新；仅同一来源失败时保留上次结果"
                      className="px-3.5 py-1.5 text-[11px] font-semibold text-[#FBF7EE] bg-[#38487E] hover:bg-[#2F3D6E] border border-[#2C3966] disabled:opacity-45 rounded-lg transition-all cursor-pointer"
                    >
                      {syncingState[name] ? "刷新中..." : "刷新模型列表"}
                    </button>
                    <button
                      type="button"
                      onClick={() => onDeleteProvider(name)}
                      className="px-3 py-1.5 text-[11px] font-medium text-[#9A3342] border border-[#A13E4C]/35 bg-[#A13E4C]/08 hover:bg-[#A13E4C]/16 rounded-lg transition-colors cursor-pointer"
                    >
                      删除提供商
                    </button>
                  </div>
                  <div className="mt-2.5 text-[10.5px] text-[#7D6E5F] break-all">
                    {entry?.endpoint ? `模型来源：${entry.endpoint}/models` : "当前连接尚未刷新模型列表；旧接口的列表不会用于当前连接。"}
                  </div>
                  <ManualModelEntry provider={name} onCommit={onCommitManualModel} />
                  {entry && entry.models.length > 0 && (
                    <ProviderModelList
                      models={entry.models}
                      enabledModels={provider.enabled_models}
                      onChangeEnabledModels={(enabled_models) =>
                        onUpdateProvider(name, { enabled_models })
                      }
                    />
                  )}
                  {entry?.last_error && status !== "ok" && (
                    <div className="mt-2.5 rounded-[3px] border border-[#B08A4E]/45 bg-[#C5A265]/12 px-3 py-2 text-[10.5px] leading-relaxed text-[#7A5926]">
                      上次同步失败：{entry.last_error}
                      {entry.models.length > 0 && `（仍保留 ${entry.models.length} 个模型）`}
                    </div>
                  )}

                  {/* Quiet Low-Contrast Footer Strip for Connection Fallbacks (Zero Accordion, Zero Visual Noise) */}
                  <div className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1.5 border-t border-[#E2D2B4]/75 pt-2 text-[10.5px] text-[#84725C]">
                    <span className="tracking-[0.04em] text-[#9A8568]">底层连接回退</span>
                    <label className="inline-flex items-center gap-1.5">
                      <span>超时(秒)</span>
                      <FallbackNumberInput
                        min={5}
                        max={600}
                        fallback={120}
                        value={provider.timeout_seconds}
                        onCommit={(timeout_seconds) => onUpdateProvider(name, { timeout_seconds })}
                        title="请求响应头与流式分片空闲超时（秒），思考模型推荐 120~180"
                        className="w-14 border-b border-[#C5A265]/55 bg-transparent px-1 py-0.5 text-right font-mono text-[11px] text-[#4C3B28] focus:border-[#8E3535] focus:outline-none"
                      />
                    </label>
                    <label className="inline-flex items-center gap-1.5">
                      <span>默认上限</span>
                      <FallbackNumberInput
                        min={128}
                        max={131072}
                        step={256}
                        fallback={4096}
                        value={provider.max_tokens}
                        onCommit={(max_tokens) => onUpdateProvider(name, { max_tokens })}
                        title="未在预设或模型档案指定 max_tokens 时的回退输出上限"
                        className="w-16 border-b border-[#C5A265]/55 bg-transparent px-1 py-0.5 text-right font-mono text-[11px] text-[#4C3B28] focus:border-[#8E3535] focus:outline-none"
                      />
                    </label>
                    <label className="inline-flex items-center gap-1.5">
                      <span>默认温度</span>
                      <FallbackNumberInput
                        min={0}
                        max={2}
                        step={0.05}
                        fallback={0.7}
                        integer={false}
                        value={provider.temperature}
                        onCommit={(temperature) => onUpdateProvider(name, { temperature })}
                        title="未在预设或模型档案指定 temperature 时的回退温度"
                        className="w-12 border-b border-[#C5A265]/55 bg-transparent px-1 py-0.5 text-right font-mono text-[11px] text-[#4C3B28] focus:border-[#8E3535] focus:outline-none"
                      />
                    </label>
                  </div>
                </div>
              );
            })}
            <div className="rounded-xl border border-[#C5A265]/32 bg-[#F4ECE0]/82 px-3.5 py-2.5 text-[11px] leading-relaxed text-[#6F6256]">
              Base URL 是兼容 OpenAI 的接口根地址；API Key 是对应服务密钥。输出上限、等待时间和采样温度统一在「星仪调律 → 对话预算」调整。
            </div>

            <details className="text-xs text-[#6F6256]">
              <summary className="cursor-pointer select-none hover:text-[#38487E] transition-colors font-medium">高级：启动时加载的提供商与能力</summary>
            {registeredCapabilities.length > 0 && (
              <div className="mt-3 border-t border-[#C5A265]/26 pt-3">
                <div className="text-[#7A5E38] text-xs font-semibold mb-2">系统能力</div>
                <div className="flex flex-wrap gap-1.5">
                  {registeredCapabilities.map((cap) => (
                    <span
                      key={cap.id}
                      className="px-2 py-0.5 rounded-md bg-[#F4ECE0] border border-[#C5A265]/34 text-[#3C312A] text-[10.5px] font-mono"
                      title={cap.description}
                    >
                      {cap.name || cap.id} ({cap.kind})
                    </span>
                  ))}
                </div>
              </div>
            )}

            {registeredProviders.length > 0 && (
              <div className="mt-3 border-t border-[#C5A265]/26 pt-3">
                <div className="text-[#7A5E38] text-xs font-semibold mb-2">已加载插件与提供商</div>
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                  {registeredProviders.map((prov) => (
                    <div
                      key={prov.id}
                      className="p-2.5 rounded-lg border border-[#C5A265]/32 bg-[#FBF7EE] flex flex-col gap-0.5 text-xs"
                    >
                      <div className="flex justify-between items-center gap-2">
                        <span className="text-[#2F2722] font-semibold font-mono truncate">{prov.name}</span>
                        <span className="flex-shrink-0 px-1.5 py-0.5 rounded border border-[#C5A265]/38 bg-[#F4ECE0] text-[#7A5E38] text-[9.5px] uppercase font-mono tracking-wider">
                          {prov.kind}
                        </span>
                      </div>
                      <span className="text-[#6F6256] text-[10.5px] leading-snug">{prov.description}</span>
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
        <div className="flex flex-col gap-3.5 text-xs">
          <div className="grid grid-cols-3 gap-1.5 rounded-xl border border-[#C5A265]/38 bg-[#F3ECE0]/92 p-1.5" role="group" aria-label="星仪调律分区">
            {([
              ["budgets", "对话预算"], ["interaction", "语言与回应"], ["window", "窗口与界面"],
            ] as const).map(([view, label]) => (
              <button key={view} type="button" aria-pressed={preferenceView === view}
                onClick={() => setPreferenceView(view)}
                className={`rounded-lg border px-3 py-2 text-xs font-semibold transition-all cursor-pointer ${preferenceView === view
                  ? "border-[#C5A265]/58 bg-[#FDFBF6] text-[#2B3766] shadow-[0_1px_4px_rgba(72,54,34,0.08)]"
                  : "border-transparent bg-transparent text-[#6F6256] hover:bg-[#F9F4E8]/70 hover:text-[#2F2722]"}`}>
                {label}
              </button>
            ))}
          </div>
          {preferenceView !== "budgets" && budgetErrors(runtimeConfig).length > 0 && (
            <button type="button" onClick={() => setPreferenceView("budgets")}
              className="rounded-xl border border-[#A13E4C]/40 bg-[#A13E4C]/08 p-3 text-left text-[#8E2F3D]">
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
    <div className="rounded-xl border border-[#C5A265]/36 bg-[#FBF7EE]/92 p-3.5 flex flex-col gap-3 mt-4">
      <div className="flex items-center justify-between border-b border-[#C5A265]/26 pb-2">
        <div className="text-xs font-semibold text-[#7A5E38]">设定书目录排版</div>
        <div className="flex gap-2">
          <button
            type="button"
            onClick={resetToDefault}
            className="px-2.5 py-1 text-[10.5px] rounded-lg bg-[#A13E4C]/08 text-[#9A3342] border border-[#A13E4C]/35 hover:bg-[#A13E4C]/16 transition-colors cursor-pointer"
          >
            恢复默认
          </button>
          <button
            type="button"
            onClick={handleSave}
            className="px-2.5 py-1 text-[10.5px] rounded-lg bg-[#38487E] text-[#FBF7EE] border border-[#2C3966] hover:bg-[#2F3D6E] transition-colors cursor-pointer"
          >
            应用排版
          </button>
        </div>
      </div>
      <div className="flex flex-col gap-4 max-h-[400px] overflow-y-auto pr-2">
        {draft.chapters?.map((chapter, cIdx) => (
          <div key={chapter.id} className="rounded-lg border border-[#C5A265]/32 bg-[#F4ECE0]/72 p-2.5">
            <div className="flex items-center gap-2 mb-2">
              <div className="flex flex-col gap-0.5">
                <button onClick={() => moveChapter(cIdx, -1)} disabled={cIdx === 0} className="text-[#7D6E5F] hover:text-[#2F2722] disabled:opacity-25 cursor-pointer">▲</button>
                <button onClick={() => moveChapter(cIdx, 1)} disabled={cIdx === draft.chapters.length - 1} className="text-[#7D6E5F] hover:text-[#2F2722] disabled:opacity-25 cursor-pointer">▼</button>
              </div>
              <input
                type="text"
                value={chapter.customTitle}
                onChange={(e) => setChapterTitle(cIdx, e.target.value)}
                className="flex-1 bg-transparent border-b border-[#C5A265]/45 text-sm font-bold text-[#7A5E38] outline-none focus:border-[#38487E]"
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
                      <button onClick={() => moveTab(cIdx, tIdx, -1)} disabled={tIdx === 0} className="text-[10px] text-[#7D6E5F] hover:text-[#2F2722] disabled:opacity-25 cursor-pointer">↑</button>
                      <button onClick={() => moveTab(cIdx, tIdx, 1)} disabled={tIdx === chapter.tabs.length - 1} className="text-[10px] text-[#7D6E5F] hover:text-[#2F2722] disabled:opacity-25 cursor-pointer">↓</button>
                    </div>
                    <input
                      type="text"
                      value={tabDef.customLabel}
                      onChange={(e) => setTabLabel(tabKey, e.target.value)}
                      className="w-32 bg-[#FDFBF6] border border-[#C5A265]/42 rounded px-2 py-0.5 text-xs text-[#2F2722] outline-none focus:border-[#38487E]"
                    />
                    <span className="text-[9px] font-mono text-[#7D6E5F]">[{tabKey}]</span>
                  </div>
                );
              })}
            </div>
          </div>
        ))}
      </div>
      <div className="text-[10px] text-[#7D6E5F] leading-relaxed mt-1">
        修改名称和顺序后点击“应用排版”生效。这些配置将保存在本地缓存中。
      </div>
    </div>
  );
};
