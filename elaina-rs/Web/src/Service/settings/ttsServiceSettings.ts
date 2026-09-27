import { useCallback, useEffect, useRef, useState } from "react";
import {
  commandBus,
  type ServiceLogTail,
} from "../commandBus";
import { listenTtsActivationState } from "../eventBus";
import {
  normalizeTtsProvider,
  ttsServiceIdForProvider,
  normalizeRuntimeConfig,
  ttsSpeechLanguageLabel,
  ttsProviderLookupKeys,
  type RuntimeConfig,
  type TtsActivationState,
  type TtsModelCatalogEntry,
} from "../tts";
import type { SettingsRuntimeController, NoticeFn, RuntimeConfigSetter } from "./settingsControllerTypes";
import { useVoiceRuntimeModeSettings } from "./voiceRuntimeModeSettings";

interface UseTtsServiceSettingsParams {
  runtimeConfig: RuntimeConfig | null;
  setRuntimeConfig: RuntimeConfigSetter;
  setTtsServices: SettingsRuntimeController["setTtsServices"];
  setTtsServiceBusy: SettingsRuntimeController["setTtsServiceBusy"];
  showSystemNotice: NoticeFn;
}

export function useTtsServiceSettings({
  runtimeConfig,
  setRuntimeConfig,
  setTtsServices,
  setTtsServiceBusy,
  showSystemNotice,
}: UseTtsServiceSettingsParams) {
  const runtimeMode = useVoiceRuntimeModeSettings(showSystemNotice);
  const [serviceLogTail, setServiceLogTail] = useState<ServiceLogTail | null>(null);
  const [activationState, setActivationState] = useState<TtsActivationState | null>(null);
  const activationClearTimerRef = useRef<number | null>(null);

  const clearActivationState = useCallback(() => {
    setActivationState(null);
    setTtsServiceBusy(null);
    if (activationClearTimerRef.current !== null) {
      window.clearTimeout(activationClearTimerRef.current);
      activationClearTimerRef.current = null;
    }
  }, [setTtsServiceBusy]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;

    void listenTtsActivationState((state) => {
      if (disposed) return;
      setActivationState(state);
      setTtsServiceBusy(
        state.phase === "ready" || state.phase === "failed"
          ? null
          : `activation:${state.target_provider}`,
      );

      // Clear terminal activation states after 30s so stale phases
      // (e.g. "stopping_previous" → "正在释放旧引擎", "rolling_back" →
      // "启动失败，正在恢复旧引擎") don't linger in the settings UI and
      // mislead the user into thinking a fallback is still in progress.
      if (state.phase === "ready" || state.phase === "failed") {
        if (activationClearTimerRef.current !== null) {
          window.clearTimeout(activationClearTimerRef.current);
        }
        activationClearTimerRef.current = window.setTimeout(() => {
          activationClearTimerRef.current = null;
          if (!disposed) {
            setActivationState(null);
          }
        }, 30_000);
      }
    }).then((cleanup) => {
      if (disposed) {
        cleanup();
      } else {
        unlisten = cleanup;
      }
    });

    return () => {
      disposed = true;
      unlisten?.();
      if (activationClearTimerRef.current !== null) {
        window.clearTimeout(activationClearTimerRef.current);
        activationClearTimerRef.current = null;
      }
    };
  }, [setTtsServiceBusy]);

  const refreshTtsServiceStatus = async () => {
    try {
      const services = await commandBus.getTtsServiceStatus();
      setTtsServices(services);
      return services;
    } catch (err) {
      console.error("Failed to read TTS service status:", err);
      showSystemNotice("语音服务状态读取失败：" + err, 5000);
      return [];
    }
  };

  const startTtsService = async (service: string) => {
    setTtsServiceBusy(service);
    try {
      await commandBus.startTtsService(service);
      showSystemNotice("语音服务启动命令已发出。加载模型可能需要几十秒，请稍后刷新端口状态。", 6000);
      window.setTimeout(() => void refreshTtsServiceStatus(), 5000);
    } catch (err) {
      showSystemNotice("语音服务启动失败：" + err, 7000);
    } finally {
      setTtsServiceBusy(null);
    }
  };

  const startAllTtsServices = async () => {
    setTtsServiceBusy("all");
    try {
      await commandBus.startAllTtsServices();
      showSystemNotice("全部语音服务启动命令已发出。它们会分别打开日志窗口，显存占用会比较高。", 7000);
      window.setTimeout(() => void refreshTtsServiceStatus(), 8000);
    } catch (err) {
      showSystemNotice("启动全部语音服务失败：" + err, 7000);
    } finally {
      setTtsServiceBusy(null);
    }
  };

  const stopTtsService = async (service: string) => {
    setTtsServiceBusy(service);
    try {
      await commandBus.stopTtsService(service);
      showSystemNotice("语音服务停止命令已发出。", 3000);
      await refreshTtsServiceStatus();
    } catch (err) {
      showSystemNotice(`语音服务停止失败: ${err}`, 5000);
    } finally {
      setTtsServiceBusy(null);
    }
  };

  const restartTtsService = async (service: string) => {
    setTtsServiceBusy(service);
    try {
      await commandBus.restartTtsService(service);
      showSystemNotice("语音服务重启命令已发出。", 4000);
      window.setTimeout(() => void refreshTtsServiceStatus(), 5000);
    } catch (err) {
      showSystemNotice(`语音服务重启失败: ${err}`, 6000);
    } finally {
      setTtsServiceBusy(null);
    }
  };

  const recoverFailedTtsServices = async () => {
    setTtsServiceBusy("recover");
    try {
      const services = await commandBus.recoverFailedTtsServices();
      setTtsServices(services);
      showSystemNotice("已请求恢复失败的语音服务。", 4000);
    } catch (err) {
      showSystemNotice(`恢复语音服务失败: ${err}`, 6000);
    } finally {
      setTtsServiceBusy(null);
    }
  };

  const readTtsServiceLogs = async (service: string) => {
    try {
      const logs = await commandBus.getTtsServiceLogs(service);
      setServiceLogTail(logs);
    } catch (err) {
      showSystemNotice(`读取服务日志失败: ${err}`, 5000);
    }
  };

  const waitForTtsServiceOnline = async (serviceId: string, timeoutMs: number = 60000) => {
    const deadline = Date.now() + timeoutMs;
    while (Date.now() < deadline) {
      const services = await commandBus.getTtsServiceStatus();
      setTtsServices(services);
      const service = services.find((item) => item.service === serviceId);
      if (service?.online) return service;
      await new Promise((resolve) => window.setTimeout(resolve, 1500));
    }
    return null;
  };

  const ensureCurrentTtsServiceReady = async () => {
    // Clear any lingering activation feedback before synthesis so stale
    // "stopping_previous" / "rolling_back" phases don't mislead the user.
    clearActivationState();

    const provider = runtimeConfig?.tts_primary.provider ?? "Style-Bert-VITS2-JPEXTRA";
    const serviceId = ttsServiceIdForProvider(provider);
    const services = await commandBus.getTtsServiceStatus();
    setTtsServices(services);
    const current = services.find((item) => item.service === serviceId);
    if (current?.online) {
      // Port is online. For providers without a model-ready probe, model_status
      // will be "unknown" — synthesis will succeed once the model finishes loading,
      // but we cannot verify that before dispatching.
      if (current.model_status === "failed") {
        throw new Error(
          `${current.label} 端口 ${current.port} 在线但模型加载失败。请检查服务日志。`,
        );
      }
      return current;
    }

    // Before starting the configured service, check whether the *other*
    // engine is unexpectedly online (e.g. a previous activation stopped the
    // configured engine but the backup stayed alive).  This avoids silently
    // falling back through the Rust cross-engine path without the user
    // understanding why the voice sounds different.
    const otherServiceId = serviceId === "style-bert-vits2-jpextra"
      ? "gpt-sovits-v2proplus"
      : "style-bert-vits2-jpextra";
    const otherService = services.find((item) => item.service === otherServiceId);
    if (otherService?.online) {
      showSystemNotice(
        `你选择的 ${normalizeTtsProvider(provider)} 当前未运行，但 ${otherService.label} 仍在线。合成时将自动回退。建议在设置中重新激活所选引擎。`,
        8000,
      );
    }

    await commandBus.startTtsService(serviceId);
    showSystemNotice(`正在启动 ${current?.label ?? normalizeTtsProvider(provider)} 语音服务，请稍等模型加载...`, 7000);
    const online = await waitForTtsServiceOnline(serviceId, 70000);
    if (!online) {
      throw new Error(
        `${current?.label ?? normalizeTtsProvider(provider)} 没有在端口 ${current?.port ?? "?"} 监听。请看刚打开的服务窗口错误日志。`,
      );
    }
    if (online.model_status === "failed") {
      throw new Error(
        `${online.label} 端口 ${online.port} 已在线但模型加载失败。请检查服务日志。`,
      );
    }
    return online;
  };

  const activateTtsProvider = async (provider: string, model: string, language: string) => {
    if (!runtimeConfig) {
      showSystemNotice("运行时配置尚未加载，暂时无法激活语音引擎。", 5000);
      return;
    }

    const normalized = normalizeTtsProvider(provider);
    setActivationState({
      operation_id: "pending",
      target_provider: normalized,
      previous_provider: runtimeConfig.tts_primary.provider,
      phase: "validating",
      active_provider: runtimeConfig.tts_primary.provider,
      model_status: "validating",
      switch_allowed: false,
    });
    setTtsServiceBusy(`activation:${normalized}`);

    try {
      const result = await commandBus.activateTtsProvider(normalized, model, language);
      const updatedConfig = {
        ...runtimeConfig,
        tts_primary: {
          provider: normalized,
          model: result.model,
        },
        companion: {
          ...runtimeConfig.companion,
          tts_speech_language: result.voice_language,
          tts_provider_language_preferences: {
            ...runtimeConfig.companion.tts_provider_language_preferences,
            [normalized]: result.voice_language,
          },
        },
      };
      const finalConfig = normalizeRuntimeConfig(updatedConfig);
      setRuntimeConfig(finalConfig);
      await refreshTtsServiceStatus();
      showSystemNotice(
        `已启用「${normalized}」，并通过${ttsSpeechLanguageLabel(result.voice_language)}语音验证。`,
        5000,
      );
    } catch (err) {
      await refreshTtsServiceStatus();
      showSystemNotice(`语音引擎启动或验证失败，当前引擎没有切换：${err}`, 9000);
    } finally {
      setTtsServiceBusy(null);
    }
  };

  const selectTtsProvider = async (provider: string) => {
    if (!runtimeConfig) return;
    try {
      const normalized = normalizeTtsProvider(provider);
      const scannedModels = await commandBus.getTtsModels() as TtsModelCatalogEntry[];
      const ttsEntry = scannedModels.find(
        (entry) => normalizeTtsProvider(entry.provider) === normalized,
      );
      let model = runtimeConfig.tts_primary.provider === normalized
        ? runtimeConfig.tts_primary.model
        : "default";
      if (ttsEntry?.type === "style-bert") {
        model = ttsEntry.models.find((item) => item !== "default")
          ?? ttsEntry.models[0]
          ?? "default";
      } else if (ttsEntry?.type === "gpt-sovits") {
        if (ttsEntry.default_or_recommended_pair) {
          model = `${ttsEntry.default_or_recommended_pair[0]} | ${ttsEntry.default_or_recommended_pair[1]}`;
        } else {
          showSystemNotice(
            "GPT-SoVITS 未找到可用模型权重对，请先在 Voice/Engines/GPT-SoVITS 下安装 GPT.ckpt 与 SoVITS.pth。",
            8000,
          );
          return;
        }
      }
      await activateTtsProvider(
        normalized,
        model,
        ttsProviderLookupKeys(normalized)
          .map((key) => runtimeConfig.companion.tts_provider_language_preferences?.[key])
          .find(Boolean)
          ?? runtimeConfig.companion.tts_speech_language
          ?? "ja",
      );
    } catch (err) {
      showSystemNotice(`无法准备语音引擎选项：${err}`, 6000);
    }
  };

  return {
    runtimeMode,
    serviceLogTail,
    setServiceLogTail,
    activationState,
    clearActivationState,
    refreshTtsServiceStatus,
    startAllTtsServices,
    startTtsService,
    stopTtsService,
    restartTtsService,
    recoverFailedTtsServices,
    readTtsServiceLogs,
    ensureCurrentTtsServiceReady,
    selectTtsProvider,
    activateTtsProvider,
  };
}
