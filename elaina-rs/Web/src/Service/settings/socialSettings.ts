import type { RuntimeConfigSetter } from "./settingsControllerTypes";
import type { CompanionConfig, RuntimeConfig } from "../tts";

interface UseSocialSettingsParams {
  runtimeConfig: RuntimeConfig | null;
  setRuntimeConfig: RuntimeConfigSetter;
}

export function useSocialSettings({
  runtimeConfig,
  setRuntimeConfig,
}: UseSocialSettingsParams) {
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

  return {
    updateCompanion,
    updateRoast,
  };
}
