import { commandBus } from "../commandBus";
import {
  normalizeTtsProvider,
  normalizeRuntimeConfig,
  ttsSpeechLanguageLabel,
  type RuntimeConfig,
} from "../tts";
import type { SettingsRuntimeController, NoticeFn, RuntimeConfigSetter } from "./settingsControllerTypes";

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
  const refreshTtsServiceStatus = async () => {
    try {
      const services = await commandBus.getTtsServiceStatus();
      setTtsServices(services);
      return services;
    } catch (err) {
      console.error("Failed to read TTS service status:", err);
      showSystemNotice("语音状态读取失败：" + err, 5000);
      return [];
    }
  };

  const activateTtsProvider = async (provider: string, model: string, language: string) => {
    if (!runtimeConfig) {
      showSystemNotice("运行时配置尚未加载，暂时无法切换语音路由。", 5000);
      return;
    }

    const normalized = normalizeTtsProvider(provider);
    setTtsServiceBusy(`apply:${normalized}`);
    try {
      const nextConfig = normalizeRuntimeConfig({
        ...runtimeConfig,
        tts_primary: {
          provider: normalized,
          model: model || "default",
        },
        companion: {
          ...runtimeConfig.companion,
          tts_speech_language: language || "ja",
          tts_provider_language_preferences: {
            ...runtimeConfig.companion.tts_provider_language_preferences,
            [normalized]: language || "ja",
          },
        },
      });
      await commandBus.saveRuntimeConfig(nextConfig);
      setRuntimeConfig(nextConfig);
      await refreshTtsServiceStatus();
      showSystemNotice(
        `已切换语音路由为「${normalized}」（${ttsSpeechLanguageLabel(nextConfig.companion.tts_speech_language)}）。`,
        4000,
      );
    } catch (err) {
      showSystemNotice(`保存语音配置失败：${err}`, 6000);
    } finally {
      setTtsServiceBusy(null);
    }
  };

  const selectTtsProvider = async (provider: string) => {
    if (!runtimeConfig) return;
    const normalized = normalizeTtsProvider(provider);
    const model = runtimeConfig.tts_primary.provider === normalized
      ? runtimeConfig.tts_primary.model
      : "default";
    const language = runtimeConfig.companion.tts_provider_language_preferences?.[normalized]
      ?? runtimeConfig.companion.tts_speech_language
      ?? "ja";
    await activateTtsProvider(normalized, model, language);
  };

  const ensureCurrentTtsServiceReady = async () => {
    const services = await commandBus.getTtsServiceStatus();
    setTtsServices(services);
    return services[0] ?? null;
  };

  return {
    refreshTtsServiceStatus,
    ensureCurrentTtsServiceReady,
    selectTtsProvider,
    activateTtsProvider,
  };
}
