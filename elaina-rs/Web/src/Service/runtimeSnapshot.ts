import type { LoreEntry, MemoryCounts, SkinInfo } from "./commandBus";
import type { RuntimeConfig, TtsServiceStatus } from "./tts";

export interface RuntimeSnapshot {
  intimacy: number;
  levelDesc: string;
  currentMood: string;
  runtimeConfig: RuntimeConfig | null;
  skins: SkinInfo[];
  currentSkinPath: string;
  selectedSkinPath: string;
  memoryCounts: MemoryCounts;
  loreEntries: LoreEntry[];
  ttsServices: TtsServiceStatus[];
  ttsServiceBusy: string | null;
}

export type RuntimeSnapshotUpdate<T> = T | ((current: T) => T);

export type RuntimeSnapshotAction =
  | { type: "set_character_state"; intimacy?: number | null; mood?: string | null }
  | { type: "set_level_description"; levelDesc: string }
  | { type: "set_runtime_config"; update: RuntimeSnapshotUpdate<RuntimeConfig | null> }
  | { type: "set_skins"; skins: SkinInfo[] }
  | { type: "set_skin_paths"; currentSkinPath?: string; selectedSkinPath?: string }
  | { type: "set_memory_counts"; memoryCounts: MemoryCounts }
  | { type: "set_lore_entries"; loreEntries: LoreEntry[] }
  | { type: "set_tts_services"; ttsServices: TtsServiceStatus[] }
  | { type: "set_tts_service_busy"; ttsServiceBusy: string | null };

export const intimacyLevelDescription = (intimacy: number) => {
  if (intimacy <= 15.0) return "冷淡、带刺的戒备关系";
  if (intimacy <= 50.0) return "正常的毒舌吐槽、冷静旁观的旅行者";
  if (intimacy <= 85.0) return "亲切的朋友、偶尔毒舌的傲娇学姐";
  return "极其温柔甜美、托付一生的旅伴";
};

export const createRuntimeSnapshot = (): RuntimeSnapshot => ({
  intimacy: 20,
  levelDesc: intimacyLevelDescription(20),
  currentMood: "Normal",
  runtimeConfig: null,
  skins: [],
  currentSkinPath: "",
  selectedSkinPath: "",
  memoryCounts: {
    dialogue_history: 0,
    user_facts: 0,
    episodic_milestones: 0,
    world_book_total: 0,
    world_book_custom: 0,
  },
  loreEntries: [],
  ttsServices: [],
  ttsServiceBusy: null,
});

const resolveUpdate = <T>(current: T, update: RuntimeSnapshotUpdate<T>) => {
  return typeof update === "function" ? (update as (current: T) => T)(current) : update;
};

export const runtimeSnapshotReducer = (
  state: RuntimeSnapshot,
  action: RuntimeSnapshotAction,
): RuntimeSnapshot => {
  switch (action.type) {
    case "set_character_state": {
      const nextIntimacy =
        typeof action.intimacy === "number" ? action.intimacy : state.intimacy;
      const nextMood = typeof action.mood === "string" ? action.mood : state.currentMood;
      return {
        ...state,
        intimacy: nextIntimacy,
        levelDesc:
          typeof action.intimacy === "number"
            ? intimacyLevelDescription(nextIntimacy)
            : state.levelDesc,
        currentMood: nextMood,
      };
    }
    case "set_level_description":
      return { ...state, levelDesc: action.levelDesc };
    case "set_runtime_config":
      return { ...state, runtimeConfig: resolveUpdate(state.runtimeConfig, action.update) };
    case "set_skins":
      return { ...state, skins: action.skins };
    case "set_skin_paths":
      return {
        ...state,
        currentSkinPath: action.currentSkinPath ?? state.currentSkinPath,
        selectedSkinPath: action.selectedSkinPath ?? state.selectedSkinPath,
      };
    case "set_memory_counts":
      return { ...state, memoryCounts: action.memoryCounts };
    case "set_lore_entries":
      return { ...state, loreEntries: action.loreEntries };
    case "set_tts_services":
      return { ...state, ttsServices: action.ttsServices };
    case "set_tts_service_busy":
      return { ...state, ttsServiceBusy: action.ttsServiceBusy };
    default:
      return state;
  }
};
