import { useCallback } from "react";
import { MODEL_PRESETS } from "./useSettingsController";
import { requestMainHandbook } from "./lumosHandbook";
import type { useSettingsController } from "./useSettingsController";
import type {
  SettingsSections,
  SettingsRuntimeData,
  SettingsControllerActions,
} from "../UI/SettingsPanel";

type SettingsController = ReturnType<typeof useSettingsController>;

interface UseSettingsPanelBindingParams {
  onClose: (beforeClose?: () => Promise<void>) => void | Promise<void>;
  onSetSelectedSkinPath: (path: string) => void;
  settings: SettingsController;
  snapshot: import("./runtimeSnapshot").RuntimeSnapshot;
}

/**
 * Assembles the domain section objects together with runtime snapshot data
 * and controller-level orchestration into the shape consumed by SettingsPanel.
 *
 * Previously this built flat SettingsPanelModel / SettingsPanelActions types;
 * now it passes the section objects directly (Phase 1 of the productization plan).
 */
export const useSettingsPanelBinding = ({
  onClose,
  onSetSelectedSkinPath,
  settings,
  snapshot,
}: UseSettingsPanelBindingParams) => {
  const handleClose = useCallback(() => {
    onClose();
  }, [onClose]);

  // ── Domain sections ────────────────────────────────────────────
  const sections: SettingsSections = {
    models: settings.models,
    providers: settings.providers,
    tts: settings.tts,
    memory: settings.memory,
    security: settings.security,
    appearance: settings.appearance,
    system: settings.system,
    lumos: settings.lumos,
  };

  // ── Runtime snapshot data (not owned by any section) ───────────
  const runtime: SettingsRuntimeData = {
    ...snapshot,
    modelPresets: MODEL_PRESETS,
  };

  // ── Controller-level orchestration ─────────────────────────────
  const actions: SettingsControllerActions = {
    onClose: handleClose,
    onOpenLumosHandbook: () => {
      void onClose(() => requestMainHandbook({ page: "journey" }));
    },
    onSetSettingsTab: settings.setSettingsTab,
    onSetSelectedSkinPath,
    autoSaveState: settings.autoSave.state,
    onRetryAutoSave: () => { void settings.autoSave.flush(); },
    onQuitApp: async () => {
      if (!await settings.appearance.flushWardrobeChanges() || !await settings.autoSave.flush()) return;
      import("./commandBus").then(({ commandBus }) => commandBus.quitApp());
    },
    onRefreshAll: settings.refreshAll,
    onForceLifeTick: settings.handleForceLifeTick,
    onResetLifeState: settings.handleResetLifeState,
  };

  return {
    sections,
    runtime,
    settingsTab: settings.settingsTab,
    registeredProviders: settings.registeredProviders,
    registeredCapabilities: settings.registeredCapabilities,
    platformCompatibility: settings.platformCompatibility,
    ttsProviderMatrix: settings.ttsProviderMatrix,
    actions,
  };
};
