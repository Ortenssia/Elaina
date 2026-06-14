import { useCallback, useEffect, useState } from "react";
import { commandBus, type ProactiveVisualRoastGrantState } from "../commandBus";
import type { RuntimeConfigSetter, NoticeFn } from "./settingsControllerTypes";
import type { CompanionConfig, ProactiveTopicResearchMode } from "../tts";

interface UseSocialSettingsParams {
  setRuntimeConfig: RuntimeConfigSetter;
  showSystemNotice: NoticeFn;
}

export function useSocialSettings({
  setRuntimeConfig,
  showSystemNotice,
}: UseSocialSettingsParams) {
  // The visual-roast checkbox reflects the active scoped SecurityGrant.
  // There is no duplicate boolean in companion config that could drift.
  const [visualRoastGrant, setVisualRoastGrant] =
    useState<ProactiveVisualRoastGrantState | null>(null);

  const refreshVisualRoastGrant = useCallback(async () => {
    try {
      const state = await commandBus.getProactiveVisualRoastGrant();
      setVisualRoastGrant(state);
    } catch (err) {
      console.error("Failed to read proactive visual-roast grant:", err);
    }
  }, []);

  useEffect(() => {
    void refreshVisualRoastGrant();
  }, [refreshVisualRoastGrant]);

  const toggleVisualRoastGrant = useCallback(
    async (enabled: boolean) => {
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
            ? "已授权定时围观吐槽截取桌面（作用域受限，可随时撤销）"
            : "已撤销定时围观吐槽的桌面截取授权",
          3000,
        );
      } catch (err) {
        showSystemNotice(`桌面截取授权切换失败: ${err}`, 5000);
        // Re-read to restore the true ledger state on failure.
        await refreshVisualRoastGrant();
      }
    },
    [refreshVisualRoastGrant, showSystemNotice],
  );

  const updateCompanion = (patch: Partial<CompanionConfig>) => {
    setRuntimeConfig((current) =>
      current
        ? {
            ...current,
            companion: { ...current.companion, ...patch },
          }
        : current,
    );
  };

  const updateRoast = (patch: Partial<CompanionConfig["roast"]>) => {
    setRuntimeConfig((current) =>
      current
        ? {
            ...current,
            companion: {
              ...current.companion,
              roast: { ...current.companion.roast, ...patch },
            },
          }
        : current,
    );
  };

  /**
   * Persist the proactive web-research policy. The backend clamps the
   * per-turn tool budget to the mode (off=0, search_only=1,
   * search_and_read=2), so the frontend only stores the mode and lets the
   * backend derive the budget. `off` never exposes web tools.
   */
  const updateProactiveTopicResearch = (mode: ProactiveTopicResearchMode) => {
    const maxToolCalls = mode === "search_and_read" ? 2 : mode === "search_only" ? 1 : 0;
    setRuntimeConfig((current) =>
      current
        ? {
            ...current,
            companion: {
              ...current.companion,
              proactive_topic_research: { mode, max_tool_calls: maxToolCalls },
            },
          }
        : current,
    );
  };

  return {
    updateCompanion,
    updateRoast,
    visualRoastGrant,
    refreshVisualRoastGrant,
    toggleVisualRoastGrant,
    updateProactiveTopicResearch,
  };
}
