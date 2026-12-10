import React, { useEffect, useState } from "react";
import { commandBus } from "../Service/commandBus";
import { MANAGED_WINDOWS } from "../Service/managedWindows";
import {
  NATIVE_TTS_PROVIDER,
  normalizeRuntimeConfig,
  type ProviderApiType,
  type ProviderConfig,
  type RuntimeConfig,
  type TtsServiceStatus,
} from "../Service/tts";
import { PROVIDER_PRESETS, providerApiInfo } from "../Service/settings/providerApiTypes";
import {
  WIZARD_STEPS,
  type WizardDraftData,
  type WizardStepId,
  type WizardVoiceMode,
} from "../Service/useFirstRunWizard";
import InteractiveSurface from "../Renderer/InteractiveSurface";
import { writeVoiceEnabledPreference } from "../Service/voicePreference";
import { elainaPropHat } from "../assets/grimoireAssets";

interface SetupWizardProps {
  currentStep: WizardStepId;
  currentStepIndex: number;
  totalSteps: number;
  wizardData: WizardDraftData;
  onAdvance: () => void;
  onRetreat: () => void;
  onUpdateData: (patch: WizardDraftData) => void;
  onComplete: (extra?: WizardDraftData) => Promise<void> | void;
  onSkip: () => Promise<void> | void;
  onConfigSaved?: (config: RuntimeConfig) => void;
  onOpenTheater?: () => Promise<void> | void;
}

const DEFAULT_MODEL_BY_PRESET: Record<string, string> = {
  DeepSeek: "deepseek-chat",
  "通义千问 · 中国内地": "qwen-plus",
  Gemini: "gemini-2.5-flash",
  Claude: "claude-sonnet-4-5",
  OpenAI: "gpt-4o-mini",
  "Kimi · 中国内地": "moonshot-v1-8k",
  "智谱 GLM": "glm-4-flash",
  OpenRouter: "deepseek/deepseek-chat",
  "硅基流动 · 中国内地": "deepseek-ai/DeepSeek-V3",
  Ollama: "qwen2.5:7b",
  "LM Studio": "local-model",
  "Vertex AI": "gemini-2.5-flash",
  "Azure OpenAI": "gpt-4o-mini",
};

const QUICK_PRESET_NAMES = [
  "DeepSeek",
  "通义千问 · 中国内地",
  "Gemini",
  "Claude",
  "OpenAI",
  "Ollama",
];

const KEY_OPTIONAL_TYPES: ProviderApiType[] = ["ollama"];

const inputClass =
  "w-full rounded-lg border border-[#c4a265]/45 bg-[#fffdf9] px-3 py-2 text-xs text-[#261f1d] placeholder:text-[#9c8f86] focus:border-[#3b66b8] focus:outline-none focus:ring-2 focus:ring-[#3b66b8]/15";

const SetupWizard: React.FC<SetupWizardProps> = ({
  currentStep,
  currentStepIndex,
  totalSteps,
  wizardData,
  onAdvance,
  onRetreat,
  onUpdateData,
  onComplete,
  onSkip,
  onConfigSaved,
  onOpenTheater,
}) => {
  const [baseConfig, setBaseConfig] = useState<RuntimeConfig | null>(null);
  const [loadingConfig, setLoadingConfig] = useState(true);
  const [ttsServices, setTtsServices] = useState<TtsServiceStatus[]>([]);
  const [skinCount, setSkinCount] = useState<number | null>(null);

  const [showKey, setShowKey] = useState(false);
  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] = useState<{ ok: boolean; message: string } | null>(null);
  const [discoveredModels, setDiscoveredModels] = useState<string[]>([]);

  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState("");

  useEffect(() => {
    let active = true;
    const loadInitial = async () => {
      try {
        const [rawCfg, ttsList, skins] = await Promise.all([
          commandBus.getRuntimeConfig().catch(() => null),
          commandBus.getTtsServiceStatus().catch(() => [] as TtsServiceStatus[]),
          commandBus.getSkins().catch(() => null),
        ]);
        if (!active) return;
        setTtsServices(ttsList);
        setSkinCount(skins ? skins.skins.length : 0);

        if (rawCfg) {
          const cfg = normalizeRuntimeConfig(rawCfg);
          setBaseConfig(cfg);
          const existingProviderName = cfg.reason_primary.provider?.trim();
          const existingProvider = existingProviderName ? cfg.providers[existingProviderName] : undefined;
          const isPlaceholder = (v?: string) => !v || !v.trim() || v.includes("${");
          const hasRealExistingProvider = Boolean(
            existingProviderName
            && existingProvider
            && !isPlaceholder(existingProvider.base_url)
            && (
              existingProvider.api_type === "ollama"
              || existingProviderName === "LM Studio"
              || !isPlaceholder(existingProvider.api_key)
            ),
          );
          const nativeOnline = ttsList.some(
            (s) => s.service === NATIVE_TTS_PROVIDER && (s.online || s.model_status === "ready"),
          );
          const ttsProvider = cfg.tts_primary.provider?.trim() ?? "";
          const isLegacyLocalTts =
            ttsProvider === NATIVE_TTS_PROVIDER
            || ttsProvider.toLowerCase().includes("style-bert-vits2")
            || ttsProvider.toLowerCase().includes("gpt-sovits");
          const initialVoiceMode: WizardVoiceMode =
            ttsProvider === NATIVE_TTS_PROVIDER && nativeOnline
              ? "native_onnx"
              : ttsProvider && !isLegacyLocalTts
                ? "remote_tts"
                : "text_only";

          if (!wizardData.provider_name) {
            if (hasRealExistingProvider && existingProviderName && existingProvider) {
              onUpdateData({
                provider_name: existingProviderName,
                provider_api_type: existingProvider.api_type ?? "openai_chat",
                provider_base_url: existingProvider.base_url ?? "",
                provider_api_key: isPlaceholder(existingProvider.api_key) ? "" : existingProvider.api_key,
                reason_model: cfg.reason_primary.model || DEFAULT_MODEL_BY_PRESET[existingProviderName] || "",
                voice_mode: wizardData.voice_mode ?? initialVoiceMode,
              });
            } else {
              const fallbackPreset = PROVIDER_PRESETS.find((p) => p.name === "DeepSeek") ?? PROVIDER_PRESETS[0];
              onUpdateData({
                provider_name: fallbackPreset.name,
                provider_api_type: fallbackPreset.apiType,
                provider_base_url: fallbackPreset.baseUrl,
                provider_api_key: "",
                reason_model: DEFAULT_MODEL_BY_PRESET[fallbackPreset.name] ?? "deepseek-chat",
                voice_mode: wizardData.voice_mode ?? initialVoiceMode,
              });
            }
          }
        }
      } finally {
        if (active) setLoadingConfig(false);
      }
    };
    void loadInitial();
    return () => {
      active = false;
    };
  }, []);

  const providerName = (wizardData.provider_name ?? "DeepSeek").trim();
  const apiType = (wizardData.provider_api_type ?? "openai_chat") as ProviderApiType;
  const baseUrl = wizardData.provider_base_url ?? "";
  const apiKey = wizardData.provider_api_key ?? "";
  const reasonModel = wizardData.reason_model ?? "";
  const voiceMode: WizardVoiceMode = wizardData.voice_mode ?? "text_only";
  const keyOptional =
    KEY_OPTIONAL_TYPES.includes(apiType) || providerName === "LM Studio";
  const hasModelCredentials =
    Boolean(providerName && baseUrl.trim() && reasonModel.trim()) &&
    (keyOptional || Boolean(apiKey.trim()));

  const nativeTtsService = ttsServices.find((s) => s.service === NATIVE_TTS_PROVIDER);
  const nativeTtsReady = Boolean(
    nativeTtsService && (nativeTtsService.online || nativeTtsService.model_status === "ready"),
  );

  const selectPreset = (presetName: string) => {
    const preset = PROVIDER_PRESETS.find((p) => p.name === presetName);
    if (!preset) return;
    setTestResult(null);
    setDiscoveredModels([]);
    const existing = baseConfig?.providers[preset.name];
    onUpdateData({
      provider_name: preset.name,
      provider_api_type: preset.apiType,
      provider_base_url: existing?.base_url || preset.baseUrl,
      provider_api_key: existing?.api_key || "",
      reason_model: DEFAULT_MODEL_BY_PRESET[preset.name] ?? "",
      skip_model: false,
    });
  };

  const handleTestConnection = async () => {
    if (!providerName || !baseUrl.trim()) {
      setTestResult({ ok: false, message: "请先填写接口地址（Base URL）。" });
      return;
    }
    if (!keyOptional && !apiKey.trim()) {
      setTestResult({ ok: false, message: "请先填入 API 密钥后再测试连通性。" });
      return;
    }
    setTesting(true);
    setTestResult(null);
    try {
      const draftCfg: ProviderConfig = {
        api_type: apiType,
        base_url: baseUrl.trim(),
        api_key: apiKey.trim(),
        timeout_seconds: 30,
        max_tokens: 4096,
        temperature: 0.7,
      };
      const result = await commandBus.refreshProviderModels(providerName, draftCfg);
      const ids = (result.models ?? []).map((m) => m.id).filter(Boolean);
      setDiscoveredModels(ids);
      if (result.status === "ok" || ids.length > 0) {
        if (!reasonModel.trim() && ids.length > 0) {
          onUpdateData({ reason_model: ids[0] });
        }
        setTestResult({
          ok: true,
          message: ids.length > 0
            ? `连接成功 · 已发现 ${ids.length} 个可用模型`
            : "连接成功 · 服务响应正常",
        });
      } else {
        setTestResult({
          ok: false,
          message: result.last_error || "接口返回异常，请检查地址与密钥。",
        });
      }
    } catch (err) {
      setTestResult({
        ok: false,
        message: `连接失败：${err instanceof Error ? err.message : String(err)}`,
      });
    } finally {
      setTesting(false);
    }
  };

  const buildUpdatedRuntimeConfig = (): RuntimeConfig | null => {
    if (!baseConfig) return null;
    const next: RuntimeConfig = {
      ...baseConfig,
      providers: { ...baseConfig.providers },
      companion: { ...baseConfig.companion },
      reason_primary: { ...baseConfig.reason_primary },
      reason_backup: { ...baseConfig.reason_backup },
      vision_primary: { ...baseConfig.vision_primary },
      asr_primary: { ...baseConfig.asr_primary },
      tts_primary: { ...baseConfig.tts_primary },
    };

    const isBlankStub = (cfg?: ProviderConfig) =>
      !cfg || ((!cfg.base_url?.trim() || cfg.base_url.includes("${")) && (!cfg.api_key?.trim() || cfg.api_key.includes("${")));

    if (!wizardData.skip_model && hasModelCredentials) {
      const prevProvider = next.providers[providerName];
      next.providers[providerName] = {
        ...(prevProvider ?? {
          timeout_seconds: 60,
          max_tokens: 4096,
          temperature: 0.7,
        }),
        api_type: apiType,
        base_url: baseUrl.trim(),
        api_key: apiKey.trim(),
      };
      next.reason_primary = {
        ...next.reason_primary,
        provider: providerName,
        model: reasonModel.trim(),
      };
      // Remove dead default template stubs (MainmodelAPI / MultimodelAPI) if still blank.
      for (const stubName of ["MainmodelAPI", "MultimodelAPI"]) {
        if (stubName !== providerName && isBlankStub(next.providers[stubName])) {
          delete next.providers[stubName];
          if (next.reason_backup.provider === stubName) {
            next.reason_backup = { provider: "", model: "" };
          }
          if (next.vision_primary.provider === stubName) {
            next.vision_primary = { provider: "", model: "" };
          }
          if (next.asr_primary.provider === stubName) {
            next.asr_primary = { provider: "", model: "" };
          }
        }
      }
    }

    if (voiceMode === "text_only") {
      next.tts_primary = { provider: "", model: "" };
      next.companion.prewarm_tts = false;
    } else if (voiceMode === "native_onnx") {
      next.tts_primary = { provider: NATIVE_TTS_PROVIDER, model: "default" };
      next.companion.prewarm_tts = true;
      next.companion.tts_speech_language = next.companion.tts_speech_language || "ja";
    } else if (voiceMode === "remote_tts") {
      const remoteUrl = (wizardData.remote_tts_base_url ?? "").trim();
      const remoteKey = (wizardData.remote_tts_api_key ?? "").trim();
      const remoteModel = (wizardData.remote_tts_model ?? "tts-1").trim() || "tts-1";
      if (remoteUrl) {
        const ttsKeyName = "RemoteTTS";
        next.providers[ttsKeyName] = {
          api_type: "openai_chat",
          base_url: remoteUrl,
          api_key: remoteKey || apiKey.trim(),
          timeout_seconds: 60,
          max_tokens: 1024,
          temperature: 0.7,
        };
        next.tts_primary = { provider: ttsKeyName, model: remoteModel };
      } else if (hasModelCredentials) {
        next.tts_primary = { provider: providerName, model: remoteModel };
      }
      next.companion.prewarm_tts = false;
    }

    return next;
  };

  const handleFinish = async (openTheaterAfter: boolean) => {
    if (saving) return;
    setSaving(true);
    setSaveError("");
    try {
      const nextCfg = buildUpdatedRuntimeConfig();
      if (nextCfg) {
        await commandBus.saveRuntimeConfig(nextCfg);
        onConfigSaved?.(nextCfg);
      }
      writeVoiceEnabledPreference(voiceMode !== "text_only");
      if (openTheaterAfter) {
        if (onOpenTheater) {
          await onOpenTheater();
        } else {
          await commandBus.openWindow(MANAGED_WINDOWS.theater);
        }
      }
      await onComplete({
        configured_via: "grimoire_setup_wizard_v2",
        voice_mode: voiceMode,
        opened_theater: openTheaterAfter,
      });
    } catch (err) {
      setSaveError(`保存配置失败：${err instanceof Error ? err.message : String(err)}`);
      setSaving(false);
    }
  };

  const stepMeta = WIZARD_STEPS[currentStepIndex] ?? WIZARD_STEPS[0];

  return (
    // Transparent full-screen companion window: only InteractiveSurface captures native pointer hits.
    <div className="pointer-events-none fixed inset-0 z-50 flex items-center justify-center p-4">
      <InteractiveSurface
        regionId="setup_wizard"
        className="w-full max-w-[540px] overflow-hidden rounded-2xl border border-[#c4a265]/55 bg-[#faf7f2]/[0.98] text-[#261f1d] shadow-[0_24px_60px_rgba(35,31,39,0.28)]"
      >
        {/* Grimoire Header */}
        <header className="relative border-b border-[#c4a265]/30 bg-gradient-to-r from-[#f5f0e8] via-[#faf7f2] to-[#f1e9dc] px-6 py-4">
          <div className="flex items-center justify-between gap-3">
            <div className="flex items-center gap-3">
              <img
                src={elainaPropHat}
                alt=""
                aria-hidden="true"
                className="h-8 w-8 object-contain opacity-85"
              />
              <div>
                <div className="text-[10px] font-semibold tracking-[0.22em] text-[#8e526b]">
                  ELAINA · 初次启程手记
                </div>
                <h1 className="mt-0.5 font-serif text-base font-semibold text-[#261f1d]">
                  {stepMeta.label}
                </h1>
              </div>
            </div>
            <button
              type="button"
              onClick={() => void onSkip()}
              className="rounded-md px-2.5 py-1 text-xs text-[#665b56] transition hover:bg-[#c4a265]/15 hover:text-[#261f1d]"
            >
              跳过向导
            </button>
          </div>
          <p className="mt-1.5 text-xs text-[#665b56]">{stepMeta.sublabel}</p>

          {/* 3-step parchment progress indicator */}
          <div className="mt-3.5 flex items-center gap-2">
            {WIZARD_STEPS.map((step, idx) => {
              const active = idx === currentStepIndex;
              const done = idx < currentStepIndex;
              return (
                <div key={step.id} className="flex flex-1 items-center gap-1.5">
                  <div
                    className={`h-1.5 flex-1 rounded-full transition-all duration-300 ${
                      active
                        ? "bg-[#3b66b8]"
                        : done
                          ? "bg-[#c4a265]"
                          : "bg-[#c4a265]/25"
                    }`}
                  />
                </div>
              );
            })}
            <span className="ml-1 text-[11px] font-medium text-[#665b56]">
              {currentStepIndex + 1} / {totalSteps}
            </span>
          </div>
        </header>

        {/* Body */}
        <div className="max-h-[420px] min-h-[290px] overflow-y-auto px-6 py-5">
          {loadingConfig ? (
            <div className="flex h-[240px] items-center justify-center text-xs text-[#665b56]">
              正在读取本地配置与运行环境…
            </div>
          ) : (
            <>
              {currentStep === "model" && (
                <div className="space-y-4">
                  {/* Quick Provider Pills */}
                  <div>
                    <div className="mb-2 text-xs font-semibold text-[#261f1d]">常用服务商</div>
                    <div className="flex flex-wrap gap-1.5">
                      {QUICK_PRESET_NAMES.map((name) => {
                        const selected = providerName === name;
                        return (
                          <button
                            key={name}
                            type="button"
                            onClick={() => selectPreset(name)}
                            className={`rounded-full border px-3 py-1 text-xs transition ${
                              selected
                                ? "border-[#3b66b8] bg-[#3b66b8] font-medium text-white shadow-sm"
                                : "border-[#c4a265]/45 bg-[#f5f0e8] text-[#261f1d] hover:border-[#c4a265] hover:bg-[#efe6d8]"
                            }`}
                          >
                            {name.replace(" · 中国内地", "")}
                          </button>
                        );
                      })}
                      <select
                        aria-label="更多模型服务商"
                        value={PROVIDER_PRESETS.some((p) => p.name === providerName) ? providerName : ""}
                        onChange={(e) => {
                          if (e.target.value) selectPreset(e.target.value);
                        }}
                        className="rounded-full border border-[#c4a265]/45 bg-[#fffdf9] px-2.5 py-1 text-xs text-[#665b56] focus:border-[#3b66b8] focus:outline-none"
                      >
                        <option value="">更多预设…</option>
                        {PROVIDER_PRESETS.map((p) => (
                          <option key={p.name} value={p.name}>
                            {p.name}
                          </option>
                        ))}
                      </select>
                    </div>
                  </div>

                  {/* Base URL */}
                  <div>
                    <label htmlFor="wizard-base-url" className="mb-1 block text-xs font-semibold text-[#261f1d]">
                      接口地址（Base URL）
                    </label>
                    <input
                      id="wizard-base-url"
                      type="url"
                      spellCheck={false}
                      autoComplete="off"
                      value={baseUrl}
                      onChange={(e) => {
                        setTestResult(null);
                        onUpdateData({ provider_base_url: e.target.value, skip_model: false });
                      }}
                      placeholder={providerApiInfo(apiType).baseUrl || "https://api.deepseek.com"}
                      className={inputClass}
                    />
                  </div>

                  {/* API Key */}
                  <div>
                    <div className="mb-1 flex items-center justify-between">
                      <label htmlFor="wizard-api-key" className="text-xs font-semibold text-[#261f1d]">
                        API 密钥
                        {keyOptional && (
                          <span className="ml-1.5 font-normal text-[#665b56]">（本地服务可留空）</span>
                        )}
                      </label>
                      <button
                        type="button"
                        onClick={() => setShowKey((v) => !v)}
                        className="text-[11px] text-[#3b66b8] hover:underline"
                      >
                        {showKey ? "隐藏" : "显示"}
                      </button>
                    </div>
                    <input
                      id="wizard-api-key"
                      type={showKey ? "text" : "password"}
                      spellCheck={false}
                      autoComplete="new-password"
                      value={apiKey}
                      onChange={(e) => {
                        setTestResult(null);
                        onUpdateData({ provider_api_key: e.target.value, skip_model: false });
                      }}
                      placeholder={keyOptional ? "本地服务无需密钥" : "sk-...（直接保存在本地 setting.yaml）"}
                      className={inputClass}
                    />
                  </div>

                  {/* Model ID + Live Test */}
                  <div>
                    <div className="mb-1 flex items-center justify-between">
                      <label htmlFor="wizard-model-id" className="text-xs font-semibold text-[#261f1d]">
                        默认对话模型
                      </label>
                      <button
                        type="button"
                        disabled={testing}
                        onClick={() => void handleTestConnection()}
                        className="rounded-md border border-[#3b66b8]/40 bg-[#3b66b8]/10 px-2.5 py-0.5 text-[11px] font-medium text-[#2a4c8c] transition hover:bg-[#3b66b8]/20 disabled:opacity-50"
                      >
                        {testing ? "正在测试连通…" : "测试连接并拉取模型"}
                      </button>
                    </div>
                    {discoveredModels.length > 0 ? (
                      <select
                        id="wizard-model-id"
                        value={reasonModel}
                        onChange={(e) => onUpdateData({ reason_model: e.target.value })}
                        className={inputClass}
                      >
                        {!discoveredModels.includes(reasonModel) && reasonModel && (
                          <option value={reasonModel}>{reasonModel}</option>
                        )}
                        {discoveredModels.map((id) => (
                          <option key={id} value={id}>
                            {id}
                          </option>
                        ))}
                      </select>
                    ) : (
                      <input
                        id="wizard-model-id"
                        type="text"
                        spellCheck={false}
                        value={reasonModel}
                        onChange={(e) => onUpdateData({ reason_model: e.target.value })}
                        placeholder="例如 deepseek-chat / qwen-plus / gemini-2.5-flash"
                        className={inputClass}
                      />
                    )}
                    {testResult && (
                      <p
                        className={`mt-2 rounded-md border px-2.5 py-1.5 text-[11px] ${
                          testResult.ok
                            ? "border-emerald-700/25 bg-emerald-50 text-emerald-800"
                            : "border-[#9e3b49]/30 bg-[#9e3b49]/10 text-[#9e3b49]"
                        }`}
                      >
                        {testResult.message}
                      </p>
                    )}
                  </div>
                </div>
              )}

              {currentStep === "voice" && (
                <div className="space-y-4">
                  {/* Live Environment Status Strip */}
                  <div className="grid grid-cols-2 gap-2.5 rounded-xl border border-[#c4a265]/35 bg-[#f5f0e8]/80 p-3 text-xs">
                    <div>
                      <div className="text-[10px] text-[#665b56]">记忆存储</div>
                      <div className="mt-0.5 font-medium text-[#261f1d]">
                        本地持久化已就绪
                      </div>
                    </div>
                    <div>
                      <div className="text-[10px] text-[#665b56]">伴侣立绘资源</div>
                      <div className="mt-0.5 font-medium text-[#261f1d]">
                        {skinCount !== null && skinCount > 0
                          ? `已检测到 ${skinCount} 套服装`
                          : "未检测到本地服装（可先体验剧场）"}
                      </div>
                    </div>
                  </div>

                  {/* 3-Way Voice Mode Selector */}
                  <div className="space-y-2">
                    <div className="text-xs font-semibold text-[#261f1d]">选择语音模式</div>
                    {[
                      {
                        id: "text_only" as WizardVoiceMode,
                        title: "先用纯文字（推荐首次体验）",
                        desc: "零额外模型依赖，响应最快；后续可随时在「星相仪」开启配音。",
                        badge: "零门槛",
                      },
                      {
                        id: "native_onnx" as WizardVoiceMode,
                        title: "本地纯 Rust ONNX 日语配音",
                        desc: nativeTtsReady
                          ? "已检测到本地 ONNX 语音权重，支持离线低延迟日语发声。"
                          : "需先在 Voice/Engines/ 放置 ONNX 权重与词典，当前未就绪。",
                        badge: nativeTtsReady ? "已就绪" : "待安装权重",
                      },
                      {
                        id: "remote_tts" as WizardVoiceMode,
                        title: "远端 OpenAI 兼容 TTS API",
                        desc: "使用云端或自建的 /audio/speech 接口合成语音。",
                        badge: "云端",
                      },
                    ].map((opt) => {
                      const active = voiceMode === opt.id;
                      return (
                        <button
                          key={opt.id}
                          type="button"
                          onClick={() => onUpdateData({ voice_mode: opt.id })}
                          className={`flex w-full items-start justify-between gap-3 rounded-xl border px-3.5 py-2.5 text-left transition ${
                            active
                              ? "border-[#3b66b8] bg-[#3b66b8]/[0.07] shadow-sm"
                              : "border-[#c4a265]/35 bg-[#fffdf9] hover:border-[#c4a265]"
                          }`}
                        >
                          <div>
                            <div className="text-xs font-semibold text-[#261f1d]">{opt.title}</div>
                            <div className="mt-0.5 text-[11px] leading-relaxed text-[#665b56]">
                              {opt.desc}
                            </div>
                          </div>
                          <span
                            className={`shrink-0 rounded-full px-2 py-0.5 text-[10px] font-medium ${
                              active
                                ? "bg-[#3b66b8] text-white"
                                : "bg-[#f5f0e8] text-[#665b56]"
                            }`}
                          >
                            {opt.badge}
                          </span>
                        </button>
                      );
                    })}
                  </div>

                  {voiceMode === "remote_tts" && (
                    <div className="space-y-2.5 rounded-xl border border-[#c4a265]/35 bg-[#f5f0e8]/60 p-3">
                      <div>
                        <label htmlFor="wizard-tts-url" className="mb-1 block text-[11px] font-semibold text-[#261f1d]">
                          TTS 接口地址（留空则复用上一步服务商）
                        </label>
                        <input
                          id="wizard-tts-url"
                          type="url"
                          spellCheck={false}
                          value={wizardData.remote_tts_base_url ?? ""}
                          onChange={(e) => onUpdateData({ remote_tts_base_url: e.target.value })}
                          placeholder="https://api.openai.com/v1"
                          className={inputClass}
                        />
                      </div>
                      <div className="grid grid-cols-2 gap-2">
                        <div>
                          <label htmlFor="wizard-tts-model" className="mb-1 block text-[11px] font-semibold text-[#261f1d]">
                            TTS 模型名
                          </label>
                          <input
                            id="wizard-tts-model"
                            type="text"
                            value={wizardData.remote_tts_model ?? "tts-1"}
                            onChange={(e) => onUpdateData({ remote_tts_model: e.target.value })}
                            placeholder="tts-1"
                            className={inputClass}
                          />
                        </div>
                        <div>
                          <label htmlFor="wizard-tts-key" className="mb-1 block text-[11px] font-semibold text-[#261f1d]">
                            TTS 密钥（可选）
                          </label>
                          <input
                            id="wizard-tts-key"
                            type="password"
                            value={wizardData.remote_tts_api_key ?? ""}
                            onChange={(e) => onUpdateData({ remote_tts_api_key: e.target.value })}
                            placeholder="留空复用对话密钥"
                            className={inputClass}
                          />
                        </div>
                      </div>
                    </div>
                  )}
                </div>
              )}

              {currentStep === "ready" && (
                <div className="space-y-4">
                  <div className="rounded-xl border border-[#c4a265]/40 bg-[#f5f0e8]/80 p-4">
                    <div className="mb-2.5 font-serif text-sm font-semibold text-[#261f1d]">
                      启程配置一览
                    </div>
                    <dl className="space-y-2 text-xs">
                      <div className="flex items-center justify-between gap-4 border-b border-[#c4a265]/20 pb-1.5">
                        <dt className="text-[#665b56]">主对话模型</dt>
                        <dd className="font-medium text-[#261f1d]">
                          {hasModelCredentials && !wizardData.skip_model
                            ? `${providerName} · ${reasonModel}`
                            : "暂未配置（稍后可在「星相仪」补充）"}
                        </dd>
                      </div>
                      <div className="flex items-center justify-between gap-4 border-b border-[#c4a265]/20 pb-1.5">
                        <dt className="text-[#665b56]">语音模式</dt>
                        <dd className="font-medium text-[#261f1d]">
                          {voiceMode === "native_onnx"
                            ? "本地纯 Rust ONNX 日语配音"
                            : voiceMode === "remote_tts"
                              ? `远端 TTS · ${wizardData.remote_tts_model || "tts-1"}`
                              : "纯文字模式"}
                        </dd>
                      </div>
                      <div className="flex items-center justify-between gap-4">
                        <dt className="text-[#665b56]">配置写入位置</dt>
                        <dd className="font-medium text-[#261f1d]">本地 Config/setting.yaml</dd>
                      </div>
                    </dl>
                  </div>

                  <p className="text-xs leading-relaxed text-[#665b56]">
                    点击下方按钮即刻保存配置并完成初始化。你可以先与桌宠伊蕾娜打个招呼，或直接打开《妮可冒险谭》剧场导入 SillyTavern 角色卡。
                  </p>

                  {saveError && (
                    <p className="rounded-lg border border-[#9e3b49]/30 bg-[#9e3b49]/10 px-3 py-2 text-xs text-[#9e3b49]">
                      {saveError}
                    </p>
                  )}

                  <div className="flex flex-col gap-2 pt-1 sm:flex-row">
                    <button
                      type="button"
                      disabled={saving}
                      onClick={() => void handleFinish(false)}
                      className="flex-1 rounded-xl bg-[#3b66b8] px-4 py-2.5 text-xs font-semibold text-white shadow-sm transition hover:bg-[#2a4c8c] disabled:opacity-50"
                    >
                      {saving ? "正在保存配置…" : "保存并进入桌面伴侣"}
                    </button>
                    <button
                      type="button"
                      disabled={saving}
                      onClick={() => void handleFinish(true)}
                      className="flex-1 rounded-xl border border-[#c4a265]/65 bg-[#f5f0e8] px-4 py-2.5 text-xs font-semibold text-[#261f1d] transition hover:bg-[#ebe3d5] disabled:opacity-50"
                    >
                      保存并打开剧场
                    </button>
                  </div>
                </div>
              )}
            </>
          )}
        </div>

        {/* Footer navigation */}
        <footer className="flex items-center justify-between border-t border-[#c4a265]/30 bg-[#f5f0e8]/70 px-6 py-3.5">
          <button
            type="button"
            onClick={onRetreat}
            disabled={currentStepIndex === 0 || saving}
            className="rounded-lg px-3.5 py-1.5 text-xs font-medium text-[#665b56] transition hover:bg-[#c4a265]/15 hover:text-[#261f1d] disabled:opacity-35"
          >
            上一步
          </button>

          {currentStep === "model" && (
            <div className="flex items-center gap-2">
              {!hasModelCredentials && (
                <button
                  type="button"
                  onClick={() => {
                    onUpdateData({ skip_model: true });
                    onAdvance();
                  }}
                  className="rounded-lg px-3 py-1.5 text-xs text-[#665b56] transition hover:bg-[#c4a265]/15 hover:text-[#261f1d]"
                >
                  稍后填写
                </button>
              )}
              <button
                type="button"
                onClick={onAdvance}
                className="rounded-lg bg-[#3b66b8] px-5 py-1.5 text-xs font-semibold text-white shadow-sm transition hover:bg-[#2a4c8c]"
              >
                下一步
              </button>
            </div>
          )}

          {currentStep === "voice" && (
            <button
              type="button"
              onClick={onAdvance}
              className="rounded-lg bg-[#3b66b8] px-5 py-1.5 text-xs font-semibold text-white shadow-sm transition hover:bg-[#2a4c8c]"
            >
              下一步
            </button>
          )}

          {currentStep === "ready" && (
            <span className="text-[11px] text-[#665b56]">
              所有选项之后均可在「星相仪」随时调整
            </span>
          )}
        </footer>
      </InteractiveSurface>
    </div>
  );
};

export default SetupWizard;
