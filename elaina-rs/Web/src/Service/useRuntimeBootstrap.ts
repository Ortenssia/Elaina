import { useEffect, useState } from "react";
import { commandBus, type OfflineTravelBridgeSnapshot, type RuntimeStatus } from "./commandBus";
import { selectStartupJourney } from "./offlineJourney";
import { normalizeRuntimeConfig, ttsServiceIdForProvider, type RuntimeConfig, type TtsServiceStatus } from "./tts";

export interface BootstrapStep {
  id: string;
  label: string;
  sublabel?: string;
  status: "pending" | "loading" | "done" | "error";
}

interface RuntimeBootstrapActions {
  setCharacterState: (intimacy?: number | null, mood?: string | null) => void;
  setLevelDesc: (levelDesc: string) => void;
  setMascotMood: (mood: string) => void;
  setRuntimeConfig: (config: RuntimeConfig) => void;
  setStatusText: (statusText: string) => void;
  setTtsServices: (services: TtsServiceStatus[]) => void;
  showSystemNotice: (text: string, durationMs?: number) => void;
}

const initialBootstrapSteps = (): BootstrapStep[] => [
  { id: "backend", label: "后台引擎连接", sublabel: "连接 Rust 核心服务", status: "loading" },
  { id: "journey", label: "旅途手记整理", sublabel: "回想这段时间的旅程", status: "loading" },
  { id: "config", label: "运行配置加载", sublabel: "读取 setting.yaml", status: "pending" },
  { id: "tts", label: "语音引擎就绪", sublabel: "Style-Bert-VITS2 / TTS", status: "pending" },
  { id: "persona", label: "角色人格唤醒", sublabel: "初始化伊蕾娜人格模块", status: "pending" },
];

const shortError = (error: unknown) => String(error).slice(0, 60);

export const useRuntimeBootstrap = (actions: RuntimeBootstrapActions) => {
  const [loadingVisible, setLoadingVisible] = useState(true);
  const [launchMode, setLaunchMode] = useState<"prod" | "dev">("prod");
  const [loadingSteps, setLoadingSteps] = useState<BootstrapStep[]>(initialBootstrapSteps);
  const [offlineJourney, setOfflineJourney] = useState<OfflineTravelBridgeSnapshot | null>(null);

  const updateLoadingStep = (id: string, patch: Partial<BootstrapStep>) => {
    setLoadingSteps((prev) => prev.map((step) => (step.id === id ? { ...step, ...patch } : step)));
  };

  useEffect(() => {
    const hash = window.location.hash.replace(/^#/, "");
    const windowTarget = hash || new URLSearchParams(window.location.search).get("window") || "main";
    if (windowTarget !== "main") {
      setLoadingVisible(false);
      return;
    }

    let disposed = false;
    const safeUpdateLoadingStep = (id: string, patch: Partial<BootstrapStep>) => {
      if (!disposed) updateLoadingStep(id, patch);
    };

    const bootstrap = async () => {
      try {
        const mode = await commandBus.getLaunchMode();
        if (!disposed) setLaunchMode(mode === "dev" ? "dev" : "prod");
      } catch (err) {
        console.warn("Failed to get launch mode, defaulting to prod:", err);
      }

      // Retry getStatus with backoff — in release builds the Rust backend may
      // still be bootstrapping when the frontend first loads.
      const bootstrapMaxRetries = 30;
      const bootstrapRetryDelayMs = 1500;
      let statusResult: RuntimeStatus | null = null;
      let lastErr: unknown = null;
      for (let attempt = 0; attempt < bootstrapMaxRetries; attempt++) {
        if (disposed) return;
        try {
          const s = await commandBus.getStatus();
          statusResult = s;
          lastErr = null;
          break;
        } catch (err) {
          lastErr = err;
          if (attempt < bootstrapMaxRetries - 1) {
            await new Promise((r) => window.setTimeout(r, bootstrapRetryDelayMs));
          }
        }
      }

      if (statusResult && !disposed) {
        actions.setCharacterState(statusResult.intimacy, statusResult.mood);
        actions.setLevelDesc(statusResult.level_description);
        actions.setMascotMood(statusResult.mood);
        actions.setStatusText("ready");
        safeUpdateLoadingStep("backend", { status: "done", sublabel: "核心服务已就绪" });
      } else {
        // All retries exhausted — mark ALL steps as error so the loading
        // screen does not remain stuck on pending steps.
        const errLabel = shortError(lastErr);
        safeUpdateLoadingStep("backend", { status: "error", sublabel: errLabel });
        safeUpdateLoadingStep("journey", { status: "error", sublabel: "后台未就绪" });
        safeUpdateLoadingStep("config", { status: "error", sublabel: "跳过（后台连接失败）" });
        safeUpdateLoadingStep("tts", { status: "error", sublabel: "跳过（后台连接失败）" });
        safeUpdateLoadingStep("persona", { status: "error", sublabel: "跳过（后台连接失败）" });
        actions.setStatusText("error");
        actions.showSystemNotice(`后台初始化失败：${String(lastErr)}`, 9000);
        return;
      }

      try {
        const life = await commandBus.getLifeState();
        if (disposed) return;
        const journey = selectStartupJourney(life.offline_travel_bridge);
        setOfflineJourney(journey);
        safeUpdateLoadingStep("journey", {
          status: "done",
          sublabel: journey ? "旅途片段已整理，可以翻阅" : "旅途时间已衔接",
        });
      } catch (err) {
        safeUpdateLoadingStep("journey", { status: "error", sublabel: shortError(err) });
      }

      safeUpdateLoadingStep("config", { status: "loading" });
      let loadedConfig: RuntimeConfig | null = null;
      try {
        const runtimeData = await commandBus.getRuntimeConfig();
        loadedConfig = normalizeRuntimeConfig(runtimeData);
        if (disposed) return;
        actions.setRuntimeConfig(loadedConfig);
        safeUpdateLoadingStep("config", {
          status: "done",
          sublabel: `TTS: ${loadedConfig.tts_primary.provider} / ${loadedConfig.tts_primary.model}`,
        });
      } catch (err) {
        safeUpdateLoadingStep("config", { status: "error", sublabel: shortError(err) });
      }

      safeUpdateLoadingStep("tts", { status: "loading" });
      const configuredProvider = loadedConfig?.tts_primary.provider ?? "Style-Bert-VITS2-JPEXTRA";
      const configuredServiceId = ttsServiceIdForProvider(configuredProvider);
      try {
        const services = await commandBus.getTtsServiceStatus();
        if (disposed) return;
        actions.setTtsServices(services);
        const configuredService = services.find((service) => service.service === configuredServiceId);
        if (configuredService?.online) {
          safeUpdateLoadingStep("tts", { status: "done", sublabel: `已在线：${configuredService.label}` });
        } else {
          const label = configuredService?.label ?? configuredProvider;
          safeUpdateLoadingStep("tts", { status: "loading", sublabel: `正在启动 ${label}，请稍候...` });
          try {
            await commandBus.startTtsService(configuredServiceId);
            const deadline = Date.now() + 60000;
            let found = false;
            while (!disposed && Date.now() < deadline) {
              await new Promise((resolve) => window.setTimeout(resolve, 2000));
              const fresh = await commandBus.getTtsServiceStatus();
              if (disposed) return;
              actions.setTtsServices(fresh);
              const service = fresh.find((item) => item.service === configuredServiceId);
              if (service?.online) {
                safeUpdateLoadingStep("tts", { status: "done", sublabel: `已在线：${service.label}` });
                found = true;
                break;
              }
            }
            if (!found) {
              safeUpdateLoadingStep("tts", {
                status: "error",
                sublabel: `${label} 未能在限时内启动，可稍后在设置中手动启动`,
              });
            }
          } catch {
            safeUpdateLoadingStep("tts", { status: "error", sublabel: "语音引擎启动指令发送失败" });
          }
        }
      } catch (err) {
        safeUpdateLoadingStep("tts", { status: "error", sublabel: shortError(err) });
      }

      safeUpdateLoadingStep("persona", { status: "loading" });
      await new Promise((resolve) => window.setTimeout(resolve, 600));
      safeUpdateLoadingStep("persona", { status: "done", sublabel: "伊蕾娜已就绪，本小姐驾到！" });
    };

    void bootstrap();

    return () => {
      disposed = true;
    };
  }, []);

  return {
    launchMode,
    loadingSteps,
    loadingVisible,
    offlineJourney,
    setLoadingVisible,
  };
};
