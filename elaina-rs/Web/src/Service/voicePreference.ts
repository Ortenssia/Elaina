const VOICE_ENABLED_STORAGE_KEY = "elaina.companion.voice-enabled.v1";

export const readVoiceEnabledPreference = (): boolean => {
  if (typeof window === "undefined") return true;
  try {
    return window.localStorage.getItem(VOICE_ENABLED_STORAGE_KEY) !== "false";
  } catch {
    return true;
  }
};

export const writeVoiceEnabledPreference = (enabled: boolean) => {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(VOICE_ENABLED_STORAGE_KEY, enabled ? "true" : "false");
  } catch {
    // The in-memory state remains authoritative when storage is unavailable.
  }
};
