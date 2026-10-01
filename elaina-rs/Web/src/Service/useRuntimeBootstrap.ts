import { useEffect, useState } from "react";
import { commandBus, type OfflineTravelBridgeSnapshot, type RuntimeStatus } from "./commandBus";
import { selectStartupJourney } from "./offlineJourney";
import { getRandomOpening } from "./openingGenerator";
import { prepareOpeningReserve, selectCachedOpening } from "./openingAudio";
import { normalizeRuntimeConfig, ttsServiceIdForProvider, type RuntimeConfig, type TtsServiceStatus } from "./tts";

export interface BootstrapStep {
  id: string;
  label: string;
  sublabel?: string;
  status: "pending" | "loading" | "done" | "error";
  background?: boolean;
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
  { id: "journey", label: "旅途手记整理", sublabel: "回想这段时间的旅程", status: "loading", background: true },
  { id: "config", label: "运行配置加载", sublabel: "读取 setting.yaml", status: "pending" },
  { id: "tts", label: "语音引擎就绪", sublabel: "Style-Bert-VITS2 / TTS", status: "pending", background: true },
  { id: "persona", label: "角色人格唤醒", sublabel: "初始化伊蕾娜人格模块", status: "pending" },
];

const shortError = (error: unknown) => String(error).slice(0, 60);

export const useRuntimeBootstrap = (actions: RuntimeBootstrapActions) => {
  const [loadingVisible, setLoadingVisible] = useState(true);
  const [launchMode, setLaunchMode] = useState<"prod" | "dev">("prod");
  const [loadingSteps, setLoadingSteps] = useState<BootstrapStep[]>(initialBootstrapSteps);
  const [offlineJourney, setOfflineJourney] = useState<OfflineTravelBridgeSnapshot | null>(null);
  const [startupOpening, setStartupOpening] = useState(getRandomOpening);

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
    let statusPollTimer: number | undefined;
    const timers = new Set<number>();
    const delay = (ms: number) => new Promise<void>((resolve) => {
      const timer = window.setTimeout(() => { timers.delete(timer); resolve(); }, ms);
      timers.add(timer);
    });
    const within = async <T,>(request: Promise<T>, ms: number): Promise<T> => {
      let timer: number | undefined;
      try {
        return await Promise.race([request, new Promise<never>((_, reject) => {
          timer = window.setTimeout(() => reject(new Error("后台初始化等待超时")), ms);
          timers.add(timer);
        })]);
      } finally {
        if (timer !== undefined) { window.clearTimeout(timer); timers.delete(timer); }
      }
    };
    const safeUpdateLoadingStep = (id: string, patch: Partial<BootstrapStep>) => {
      if (!disposed) updateLoadingStep(id, patch);
    };

    const bootstrap = async () => {
      void within(commandBus.getLaunchMode(), 3000).then((mode) => {
        if (!disposed) setLaunchMode(mode === "dev" ? "dev" : "prod");
      }).catch((err) => {
        console.warn("Failed to get launch mode, defaulting to prod:", err);
      });

      // One wall-clock budget, including IPC latency. Native status discovery
      // fails fast while pending and reports terminal bootstrap errors.
      const deadline = Date.now() + 30_000;
      let statusResult: RuntimeStatus | null = null;
      let lastErr: unknown = null;
      while (Date.now() < deadline) {
        if (disposed) return;
        try {
          const s = await within(commandBus.getStatus(), Math.max(1, deadline - Date.now()));
          statusResult = s;
          lastErr = null;
          break;
        } catch (err) {
          lastErr = err;
          if (String(err).includes("Backend bootstrap failed:")) break;
          const remaining = deadline - Date.now();
          if (remaining > 0) await delay(Math.min(500, remaining));
        }
      }

      if (disposed) return;
      if (statusResult) {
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

      const loadJourney = async () => { try {
        const life = await within(commandBus.getLifeState(), 30_000);
        if (disposed) return;
        const journey = selectStartupJourney(life.offline_travel_bridge);
        setOfflineJourney(journey);
        safeUpdateLoadingStep("journey", {
          status: "done",
          sublabel: journey ? "旅途片段已整理，可以翻阅" : "旅途时间已衔接",
        });
      } catch (err) {
        safeUpdateLoadingStep("journey", { status: "error", sublabel: shortError(err) });
      } };
      void loadJourney();

      safeUpdateLoadingStep("config", { status: "loading" });
      let loadedConfig: RuntimeConfig | null = null;
      try {
        const runtimeData = await within(commandBus.getRuntimeConfig(), 5000);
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
      if (disposed) return;
      let selectedOpening = getRandomOpening();
      if (loadedConfig) {
        try {
          selectedOpening = await within(selectCachedOpening(loadedConfig.companion.tts_speech_language || "ja"), 1200);
        } catch (error) {
          console.warn("Opening audio cache unavailable; using text fallback:", error);
        }
      }
      if (disposed) return;
      setStartupOpening(selectedOpening);
      safeUpdateLoadingStep("persona", { status: "done", sublabel: "伊蕾娜已就绪，本小姐驾到！" });

      safeUpdateLoadingStep("tts", { status: "loading", sublabel: "正在启动语音服务，准备模型与试合成..." });
      const configuredProvider = loadedConfig?.tts_primary.provider ?? "Style-Bert-VITS2-JPEXTRA";
      const configuredServiceId = ttsServiceIdForProvider(configuredProvider);
      let probing = true;
      const pollService = async () => {
        try {
          const services = await commandBus.getTtsServiceStatus();
          if (disposed || !probing) return;
          actions.setTtsServices(services);
          const service = services.find(item => item.service === configuredServiceId);
          safeUpdateLoadingStep("tts", { status: "loading", sublabel: service?.online
            ? `${service.label} 服务已连接，正在加载模型并验证语音合成...`
            : `正在启动 ${service?.label ?? configuredProvider}...` });
        } catch { /* The readiness request owns the terminal error. */ }
        if (!disposed && probing) statusPollTimer = window.setTimeout(() => { void pollService(); }, 1000);
      };
      void pollService();
      try {
        if (!loadedConfig) throw new Error("运行配置未加载，无法验证语音模型");
        // A listening port is not model readiness. This only succeeds after an
        // uncached silent synthesis from this exact primary route has passed.
        await commandBus.prepareTtsService(configuredServiceId, loadedConfig.tts_primary.model);
        safeUpdateLoadingStep("tts", { status: "done", sublabel: `${configuredProvider} 模型已就绪，语音试合成通过` });
        void prepareOpeningReserve(loadedConfig.companion.tts_speech_language || "ja", selectedOpening, () => disposed)
          .catch(error => console.warn("Opening audio reserve preparation failed:", error));
      } catch (error) {
        safeUpdateLoadingStep("tts", { status: "error", sublabel: `语音模型尚未就绪：${shortError(error)}` });
      } finally {
        probing = false;
        window.clearTimeout(statusPollTimer);
      }
    };

    void bootstrap();

    return () => {
      disposed = true;
      window.clearTimeout(statusPollTimer);
      timers.forEach((timer) => window.clearTimeout(timer));
    };
  }, []);

  return {
    launchMode,
    loadingSteps,
    loadingVisible,
    offlineJourney,
    startupOpening,
    setLoadingVisible,
  };
};
