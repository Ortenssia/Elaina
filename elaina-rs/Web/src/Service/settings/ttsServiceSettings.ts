import { useState } from "react";
import {
  commandBus,
  type ServiceLogTail,
} from "../commandBus";
import {
  normalizeTtsProvider,
  ttsServiceIdForProvider,
  normalizeRuntimeConfig,
  ttsSpeechLanguageLabel,
  type RuntimeConfig,
  type TtsModelCatalogEntry,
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
  const [serviceLogTail, setServiceLogTail] = useState<ServiceLogTail | null>(null);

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

  const selectTtsProvider = async (provider: string) => {
    if (!runtimeConfig) return;
    try {
      const normalized = normalizeTtsProvider(provider);
      const scannedModels = await commandBus.getTtsModels() as TtsModelCatalogEntry[];
      
      const ttsEntry = scannedModels.find(e => normalizeTtsProvider(e.provider) === normalized);
      let model = "default";
      if (ttsEntry) {
        if (ttsEntry.type === "style-bert") {
          model = ttsEntry.models.find(m => m !== "default") ?? ttsEntry.models[0] ?? "default";
        } else if (ttsEntry.type === "gpt-sovits" && ttsEntry.default_or_recommended_pair) {
          model = `${ttsEntry.default_or_recommended_pair[0]} | ${ttsEntry.default_or_recommended_pair[1]}`;
        }
      } else {
        model = runtimeConfig.tts_primary.provider === normalized && runtimeConfig.tts_primary.model ? runtimeConfig.tts_primary.model : "default";
      }

      if (normalized.startsWith("GPT-SoVITS") && model === "default") {
        throw new Error(`${normalized} 没有发现可用的 GPT/SoVITS 权重对。`);
      }
      const updatedConfig = {
        ...runtimeConfig,
        tts_primary: {
          provider: normalized,
          model,
        },
      };
      const finalConfig = normalizeRuntimeConfig(updatedConfig);
      setRuntimeConfig(finalConfig);
      await commandBus.saveRuntimeConfig(finalConfig);
      showSystemNotice(
        `已将语音合成引擎切换为「${normalized}」，语音语言「${ttsSpeechLanguageLabel(finalConfig.companion.tts_speech_language)}」`,
        5000,
      );
    } catch (err) {
      showSystemNotice("切换语音服务失败: " + err, 5000);
    }
  };

  const activateTtsProvider = async (provider: string, model: string, language: string) => {
    try {
      await commandBus.activateTtsProvider(provider, model, language);
    } catch (err) {
      showSystemNotice(`婵€娲昏闊虫湇鍔″け璐?: ${err}`, 5000);
    }
  };

  return {
    serviceLogTail,
    setServiceLogTail,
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
