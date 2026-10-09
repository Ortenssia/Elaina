import type { VoiceRuntimeMode, VoiceRuntimeModeStatus } from "../tts";
import type { useModelSettings } from "./modelSettings";
import type { useProviderSettings } from "./providerSettings";
import type { useTtsServiceSettings } from "./ttsServiceSettings";
import type { useMemorySettings } from "./memorySettings";
import type { useSecuritySettings } from "./securitySettings";
import type { useAppearanceSettings } from "./appearanceSettings";
import type { useSystemSettings } from "./systemSettings";
import type { useLumosSettings } from "./lumosSettings";

export type SettingsModelsSection = ReturnType<typeof useModelSettings>;
export type SettingsProvidersSection = ReturnType<typeof useProviderSettings>;
export type SettingsTtsSection = Omit<
  ReturnType<typeof useTtsServiceSettings>,
  "setServiceLogTail" | "clearActivationState"
>;
export type SettingsMemorySection = ReturnType<typeof useMemorySettings>;
export type SettingsSecuritySection = ReturnType<typeof useSecuritySettings>;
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

export interface VoiceRuntimeModeSection {
  status: VoiceRuntimeModeStatus | null;
  busy: boolean;
  error: string | null;
  refresh: (service: string) => Promise<void>;
  save: (mode: VoiceRuntimeMode, service: string) => Promise<void>;
  restart: (service: string) => Promise<void>;
}
