import type { useModelSettings } from "./modelSettings";
import type { useProviderSettings } from "./providerSettings";
import type { useTtsServiceSettings } from "./ttsServiceSettings";
import type { useMemorySettings } from "./memorySettings";
import type { useAppearanceSettings } from "./appearanceSettings";
import type { useSystemSettings } from "./systemSettings";
import type { useLumosSettings } from "./lumosSettings";

export type SettingsModelsSection = ReturnType<typeof useModelSettings>;
export type SettingsProvidersSection = ReturnType<typeof useProviderSettings>;
export type SettingsTtsSection = ReturnType<typeof useTtsServiceSettings>;
export type SettingsMemorySection = ReturnType<typeof useMemorySettings>;
export type SettingsAppearanceSection = Omit<
  ReturnType<typeof useAppearanceSettings>,
  | "flushWardrobeChanges"
  | "setWardrobeStatus"
  | "setWardrobeStatusText"
  | "setHasWardrobePreview"
  | "setWardrobePreviewToken"
  | "setWardrobePreviewRevision"
  | "outfitProfile"
>;
export type SettingsSystemSection = ReturnType<typeof useSystemSettings>;
export type SettingsLumosSection = ReturnType<typeof useLumosSettings>;
