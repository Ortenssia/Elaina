import { useCallback, useEffect, useRef, useState } from "react";
import { createSettingsReadRegistry, requireSettingsSlices } from "./refreshSettingsSlices";
import {
  commandBus,
  type EnvironmentStateSnapshot,
  type InternalMonologueSnapshot,
  type LifeIntentSnapshot,
  type LifeNarrativeSnapshot,
  type LifeStateSnapshot,
  type ProactiveVisualRoastGrantState,
} from "../commandBus";
import type { CompanionConfig, ProactiveTopicResearchMode } from "../tts";
import type { NoticeFn, RuntimeConfigSetter } from "./settingsControllerTypes";

interface UseLumosSettingsParams {
  setRuntimeConfig: RuntimeConfigSetter;
  showSystemNotice: NoticeFn;
}

export function useLumosSettings({
  setRuntimeConfig,
  showSystemNotice,
}: UseLumosSettingsParams) {
  const settingsReads = useRef(createSettingsReadRegistry()).current;
  const [lifeState, setLifeState] = useState<LifeStateSnapshot | null>(null);
  const [lifeNarrative, setLifeNarrative] = useState<LifeNarrativeSnapshot | null>(null);
  const [environmentState, setEnvironmentState] = useState<EnvironmentStateSnapshot | null>(null);
  const [lifeIntents, setLifeIntents] = useState<LifeIntentSnapshot | null>(null);
  const [internalMonologue, setInternalMonologue] = useState<InternalMonologueSnapshot | null>(null);
  const [visualRoastGrant, setVisualRoastGrant] =
    useState<ProactiveVisualRoastGrantState | null>(null);

  const refreshVisualRoastGrant = useCallback(async () => {
    try {
      setVisualRoastGrant(await commandBus.getProactiveVisualRoastGrant());
    } catch (err) {
      console.error("Failed to read proactive visual-roast grant:", err);
    }
  }, []);

  useEffect(() => {
    void refreshVisualRoastGrant();
  }, [refreshVisualRoastGrant]);

  const load = async () => requireSettingsSlices([
    { name: "生命状态", refresh: () => settingsReads.read("生命状态", () => commandBus.getLifeState(), setLifeState) },
    { name: "生活叙事", refresh: () => settingsReads.read("生活叙事", () => commandBus.getLifeNarrative(), setLifeNarrative) },
    { name: "环境", refresh: () => settingsReads.read("环境", () => commandBus.getEnvironmentAwareness(), setEnvironmentState) },
    { name: "生活意图", refresh: () => settingsReads.read("生活意图", () => commandBus.getLifeIntents(12), setLifeIntents) },
    { name: "独白", refresh: () => settingsReads.read("独白", () => commandBus.getInternalMonologue(12), setInternalMonologue) },
  ]);

  const publishEnvironmentState: typeof setEnvironmentState = (value) =>
    settingsReads.publish("环境", value, setEnvironmentState);

  const handleSetEnvironmentPermission = async (granted: boolean) => {
    try {
      const updated = await commandBus.setEnvironmentPermission(granted);
      publishEnvironmentState(updated);
      showSystemNotice(`已${granted ? "开启" : "关闭"}环境感知权限。`, 3000);
    } catch (err) {
      showSystemNotice(`更新环境感知权限失败: ${err}`, 5000);
    }
  };

  const updateCompanion = (patch: Partial<CompanionConfig>) => {
    setRuntimeConfig((current) => current ? {
      ...current,
      companion: { ...current.companion, ...patch },
    } : current);
  };

  const updateRoast = (patch: Partial<CompanionConfig["roast"]>) => {
    setRuntimeConfig((current) => current ? {
      ...current,
      companion: {
        ...current.companion,
        roast: { ...current.companion.roast, ...patch },
      },
    } : current);
  };

  const toggleVisualRoastGrant = useCallback(async (enabled: boolean) => {
    try {
      const result = await commandBus.setProactiveVisualRoastGrant(enabled);
      setVisualRoastGrant({
        source: result.source,
        target: result.target,
        origin: result.origin,
        granted: result.granted,
      });
      showSystemNotice(
        enabled
          ? "已授权 Lumos 定时观察桌面（作用域受限，可随时撤销）"
          : "已撤销 Lumos 的定时桌面观察授权",
        3000,
      );
    } catch (err) {
      showSystemNotice(`桌面观察授权切换失败: ${err}`, 5000);
      await refreshVisualRoastGrant();
    }
  }, [refreshVisualRoastGrant, showSystemNotice]);

  const updateProactiveTopicResearch = (mode: ProactiveTopicResearchMode) => {
    const maxToolCalls = mode === "search_and_read" ? 2 : mode === "search_only" ? 1 : 0;
    setRuntimeConfig((current) => current ? {
      ...current,
      companion: {
        ...current.companion,
        proactive_topic_research: { mode, max_tool_calls: maxToolCalls },
      },
    } : current);
  };

  return {
    lifeState,
    lifeNarrative,
    environmentState,
    lifeIntents,
    internalMonologue,
    setEnvironmentState: publishEnvironmentState,
    load,
    handleSetEnvironmentPermission,
    updateCompanion,
    updateRoast,
    visualRoastGrant,
    toggleVisualRoastGrant,
    updateProactiveTopicResearch,
  };
}
