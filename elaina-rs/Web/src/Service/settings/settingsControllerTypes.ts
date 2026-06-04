import type {
  LoreEntry,
  MemoryCounts,
  SkinInfo,
} from "../commandBus";
import type { RuntimeSnapshotUpdate } from "../runtimeSnapshot";
import type { RuntimeConfig, TtsServiceStatus } from "../tts";

export interface SettingsRuntimeSnapshot {
  runtimeConfig: RuntimeConfig | null;
  selectedSkinPath: string;
}

export interface SettingsRuntimeController {
  snapshot: SettingsRuntimeSnapshot;
  setCharacterState: (intimacy?: number | null, mood?: string | null) => void;
  setRuntimeConfig: (update: RuntimeSnapshotUpdate<RuntimeConfig | null>) => void;
  setSkins: (skins: SkinInfo[]) => void;
  setCurrentSkinPath: (currentSkinPath: string) => void;
  setSelectedSkinPath: (selectedSkinPath: string) => void;
  setMemoryCounts: (memoryCounts: MemoryCounts) => void;
  setLoreEntries: (loreEntries: LoreEntry[]) => void;
  setTtsServices: (ttsServices: TtsServiceStatus[]) => void;
  setTtsServiceBusy: (ttsServiceBusy: string | null) => void;
}

export interface UseSettingsControllerParams {
  runtime: SettingsRuntimeController;
  showSettings: boolean;
  setMascotMood: (mood: string) => void;
  showSystemNotice: (text: string, durationMs?: number) => void;
  confirmAction: (message: string, options?: { confirmLabel?: string; danger?: boolean }) => Promise<boolean>;
}

export type NoticeFn = UseSettingsControllerParams["showSystemNotice"];
export type RuntimeConfigSetter = SettingsRuntimeController["setRuntimeConfig"];
