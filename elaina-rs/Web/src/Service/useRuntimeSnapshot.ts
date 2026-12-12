import { useMemo, useReducer } from "react";
import type { LoreEntry, MemoryCounts, SkinInfo } from "./commandBus";
import {
  createRuntimeSnapshot,
  runtimeSnapshotReducer,
  type RuntimeSnapshot,
  type RuntimeSnapshotUpdate,
} from "./runtimeSnapshot";
import type { RuntimeConfig, TtsServiceStatus } from "./tts";

export interface RuntimeSnapshotHandle {
  snapshot: RuntimeSnapshot;
  setCharacterState: (intimacy?: number | null, mood?: string | null) => void;
  setIntimacy: (intimacy: number) => void;
  setLevelDesc: (levelDesc: string) => void;
  setCurrentMood: (mood: string) => void;
  setRuntimeConfig: (update: RuntimeSnapshotUpdate<RuntimeConfig | null>) => void;
  setSkins: (skins: SkinInfo[]) => void;
  setCurrentSkinPath: (currentSkinPath: string) => void;
  setSelectedSkinPath: (selectedSkinPath: string) => void;
  setMemoryCounts: (memoryCounts: MemoryCounts) => void;
  setLoreEntries: (loreEntries: LoreEntry[]) => void;
  setTtsServices: (ttsServices: TtsServiceStatus[]) => void;
  setTtsServiceBusy: (ttsServiceBusy: string | null) => void;
}

export const useRuntimeSnapshot = (): RuntimeSnapshotHandle => {
  const [snapshot, dispatch] = useReducer(
    runtimeSnapshotReducer,
    undefined,
    createRuntimeSnapshot,
  );

  const actions = useMemo(() => ({
    setCharacterState: (intimacy?: number | null, mood?: string | null) =>
      dispatch({ type: "set_character_state", intimacy, mood }),
    setIntimacy: (intimacy: number) =>
      dispatch({ type: "set_character_state", intimacy }),
    setLevelDesc: (levelDesc: string) =>
      dispatch({ type: "set_level_description", levelDesc }),
    setCurrentMood: (mood: string) => dispatch({ type: "set_character_state", mood }),
    setRuntimeConfig: (update: RuntimeSnapshotUpdate<RuntimeConfig | null>) =>
      dispatch({ type: "set_runtime_config", update }),
    setSkins: (skins: SkinInfo[]) => dispatch({ type: "set_skins", skins }),
    setCurrentSkinPath: (currentSkinPath: string) =>
      dispatch({ type: "set_skin_paths", currentSkinPath }),
    setSelectedSkinPath: (selectedSkinPath: string) =>
      dispatch({ type: "set_skin_paths", selectedSkinPath }),
    setMemoryCounts: (memoryCounts: MemoryCounts) =>
      dispatch({ type: "set_memory_counts", memoryCounts }),
    setLoreEntries: (loreEntries: LoreEntry[]) =>
      dispatch({ type: "set_lore_entries", loreEntries }),
    setTtsServices: (ttsServices: TtsServiceStatus[]) =>
      dispatch({ type: "set_tts_services", ttsServices }),
    setTtsServiceBusy: (ttsServiceBusy: string | null) =>
      dispatch({ type: "set_tts_service_busy", ttsServiceBusy }),
  }), [dispatch]);

  return useMemo(() => ({
    snapshot,
    ...actions,
  }), [actions, snapshot]);
};
