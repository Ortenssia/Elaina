/** Canonical Lumos projection. This is host state, never model-authored data. */
export interface CompanionLifeState {
  schema_id: "elaina.companion-state.v1";
  snapshot_id: string;
  as_of: string;
  mood: string;
  energy_level: number;
  energy_label: string;
  rest_need: number;
  activity?: "sleep" | "rest" | "quiet_companionship" | "conversation" | "travel";
  voice_tone: string;
  max_motions_per_turn: number;
}

export interface HistoricalLifeState {
  snapshot_id: string; as_of: string; mood: string;
  energy_basis_points: number; energy_label: string; rest_basis_points: number;
  activity: NonNullable<CompanionLifeState["activity"]>;
  local_hour: number; utc_offset_minutes: number;
}
const activities: Record<string, string> = {
  sleep: "睡眠", rest: "休息", quiet_companionship: "安静陪伴",
  conversation: "交谈", travel: "旅行",
};
export const lifeActivityLabel = (value?: string) => value ? activities[value] ?? "尚无记录" : "尚无记录";

const moods: Record<string, string> = {
  Excited: "兴奋", Happy: "愉快", Content: "满足", Alert: "专注", Normal: "平静",
  Tired: "倦怠", Upset: "烦躁", Sad: "低落", Withdrawn: "沉静",
  Teasing: "调皮", Sulking: "闹别扭", Angry: "生气", Proud: "得意",
};
const energies: Record<string, string> = {
  Energetic: "精神充沛", Normal: "状态平稳", Tired: "有些疲惫", Exhausted: "筋疲力尽",
};
export const lifeMoodLabel = (value: string) => moods[value] ?? "尚无记录";
export const lifeEnergyLabel = (value: string) => energies[value] ?? "尚无记录";

export const parseCompanionLifeState = (value: unknown): CompanionLifeState | null => {
  if (!value || typeof value !== "object" || Array.isArray(value)) return null;
  const state = value as Record<string, unknown>;
  if (state.schema_id !== "elaina.companion-state.v1"
    || typeof state.snapshot_id !== "string" || !state.snapshot_id || state.snapshot_id.length > 256
    || typeof state.as_of !== "string" || !Number.isFinite(Date.parse(state.as_of))
    || typeof state.mood !== "string" || !Object.prototype.hasOwnProperty.call(moods, state.mood)
    || typeof state.energy_label !== "string" || !Object.prototype.hasOwnProperty.call(energies, state.energy_label)
    || typeof state.energy_level !== "number" || !Number.isFinite(state.energy_level)
    || state.energy_level < 0 || state.energy_level > 1
    || typeof state.rest_need !== "number" || !Number.isFinite(state.rest_need)
    || state.rest_need < 0 || state.rest_need > 1
    || (state.activity !== undefined && !["sleep", "rest", "quiet_companionship", "conversation", "travel"].includes(String(state.activity)))
    || typeof state.voice_tone !== "string" || state.voice_tone.length > 160
    || typeof state.max_motions_per_turn !== "number" || !Number.isInteger(state.max_motions_per_turn)
    || state.max_motions_per_turn < 0 || state.max_motions_per_turn > 6) return null;
  return state as unknown as CompanionLifeState;
};
