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
    // The in-memory state remains authoritative for this Webview when storage
    // is unavailable; the custom event still synchronizes same-window users.
  }
  window.dispatchEvent(new CustomEvent("elaina-voice-preference", { detail: enabled }));
};

export const subscribeVoiceEnabledPreference = (listener: (enabled: boolean) => void) => {
  if (typeof window === "undefined") return () => undefined;
  const onStorage = (event: StorageEvent) => {
    if (event.key === VOICE_ENABLED_STORAGE_KEY) listener(event.newValue !== "false");
  };
  const onLocalPreference = (event: Event) => {
    const enabled = (event as CustomEvent<unknown>).detail;
    if (typeof enabled === "boolean") listener(enabled);
  };
  window.addEventListener("storage", onStorage);
  window.addEventListener("elaina-voice-preference", onLocalPreference);
  return () => {
    window.removeEventListener("storage", onStorage);
    window.removeEventListener("elaina-voice-preference", onLocalPreference);
  };
};
