import { listen as tauriListen, type EventCallback, type UnlistenFn } from "@tauri-apps/api/event";
import { commandBus } from "./commandBus";
import type { CompanionPresentationLayout } from "./commandBus";
import type { TtsActivationState } from "./tts";

const waitForEventRegistrationTurn = () =>
  new Promise<void>((resolve) => window.setTimeout(resolve, 0));

const isMissingHandlerIdRace = (error: unknown) =>
  String(error).includes("handlerId");

/**
 * Wrapper around Tauri's `listen` that hardens the returned unlisten function.
 *
 * Tauri resolves `listen()` after queueing its registration script, so React
 * StrictMode can request cleanup before that script creates the listener
 * entry. Tauri's unregister script then reads `listeners[eventId].handlerId`
 * from an entry that does not exist yet. Yielding before cleanup and retrying
 * only that known race lets the queued registration settle without masking
 * unrelated failures.
 */
export const safeListen = async <T>(
  name: string,
  handler: EventCallback<T>,
): Promise<UnlistenFn> => {
  const unlisten = await tauriListen(name, handler);
  let cleanupStarted = false;

  return () => {
    if (cleanupStarted) return;
    cleanupStarted = true;

    void (async () => {
      const maxAttempts = 3;
      for (let attempt = 0; attempt < maxAttempts; attempt++) {
        await waitForEventRegistrationTurn();
        try {
          await unlisten();
          return;
        } catch (error) {
          if (!isMissingHandlerIdRace(error) || attempt === maxAttempts - 1) {
            throw error;
          }
        }
      }
    })().catch((error) => {
      console.warn(`Failed to unregister Tauri event listener '${name}':`, error);
    });
  };
};


export interface ObjectEventEnvelope {
  protocol_version: string;
  id: string;
  source: string;
  target?: string | null;
  kind: string | Record<string, unknown>;
  correlation_id?: string | null;
  causation_id?: string | null;
  status?: string | null;
  payload?: Record<string, unknown>;
  error?: {
    kind: string | Record<string, unknown>;
    code: string;
    message: string;
    retryable?: boolean;
    details?: unknown;
  } | null;
  timestamp: string;
}

export interface SemanticEventPayload {
  event_type:
    | "message_raw_received"
    | "reply_parsed"
    | "world_info_injected"
    | "action_extracted"
    | "voice_text_ready"
    | "voice_text_skipped"
    | "voice_text_failed"
    | "expression_changed"
    | string;
  payload: any;
}

interface CompanionEventBusHandlers {
  onZhToken?: (text: string) => void;
  onJaSentence?: (text: string) => void;
  onActionChanged?: (action: string) => void;
  onMoodChanged?: (mood: string) => void;
  onStreamFinished?: () => void;
  onConsolidated?: (mood: string | null, intimacy: number | null) => void;
  onDialogueError?: (text: string) => void;
  onTtsSynthesized?: (wavPath: string) => void;
  onTtsError?: (text: string) => void;
  onTtsActivationState?: (state: TtsActivationState) => void;
  onVisionResult?: (summary: string) => void;
  onAsrResult?: (text: string) => void;
  onObjectEvent?: (event: ObjectEventEnvelope) => void;
  onSemanticEvent?: (event: SemanticEventPayload) => void;
  onProcessCrashed?: (id: string) => void;
  onSkinChanged?: (path: string, isPreview: boolean) => void;
  onSkinCacheRefreshed?: (path: string) => void;
  onCharacterChanged?: (id: string) => void;
  onWardrobeConflict?: (path: string) => void;
}

const parsePayload = (payload: unknown) => {
  if (typeof payload === "string") {
    try {
      return JSON.parse(payload);
    } catch {
      return {};
    }
  }
  return payload as Record<string, unknown>;
};

export const listenTtsActivationState = (handler: (state: TtsActivationState) => void) =>
  safeListen("multimodal-event", (event) => {
    const payload = parsePayload(event.payload);
    if (!payload || typeof payload !== "object" || !("TtsActivationState" in payload)) return;
    handler(payload.TtsActivationState as TtsActivationState);
  });

export const listenForWardrobeConflict = (handler: (path: string) => void) =>
  safeListen("ui-event", (event) => {
    const payload = parsePayload(event.payload);
    if (!payload || typeof payload !== "object" || !("WardrobeConflict" in payload)) return;
    const path = String((payload.WardrobeConflict as { path?: string }).path ?? "");
    if (path) handler(path);
  });

export const listenForSkinChanges = (handler: (path: string, isPreview: boolean) => void) =>
  safeListen("ui-event", (event) => {
    const payload = parsePayload(event.payload);
    if (!payload || typeof payload !== "object" || !("SkinChanged" in payload)) return;
    const data = payload.SkinChanged as { path?: string; is_preview?: boolean };
    const path = String(data.path ?? "");
    const isPreview = data.is_preview === true;
    if (path) handler(path, isPreview);
  });

export const listenForPresentationLayoutChanges = (
  handler: (layout: CompanionPresentationLayout) => void,
) =>
  safeListen("ui-event", (event) => {
    const payload = parsePayload(event.payload);
    if (!payload || typeof payload !== "object" || !("PresentationLayoutChanged" in payload)) {
      return;
    }
    const data = payload.PresentationLayoutChanged as {
      layout?: CompanionPresentationLayout;
    };
    if (data.layout) handler(data.layout);
  });

export const wireCompanionEventBus = async (handlers: CompanionEventBusHandlers) => {
  const unObject = await safeListen("object-event", (event) => {
    const payload = parsePayload(event.payload);
    if (!payload || typeof payload !== "object") return;
    if (typeof payload.id !== "string" || typeof payload.source !== "string") return;
    handlers.onObjectEvent?.(payload as unknown as ObjectEventEnvelope);
  });

  const unDialogue = await safeListen("dialogue-event", (event) => {
    const payload = parsePayload(event.payload);
    if (!payload || typeof payload !== "object") return;

    if ("ZhToken" in payload) {
      const text = String((payload.ZhToken as { text?: string }).text ?? "");
      handlers.onZhToken?.(text);
      return;
    }
    if ("JaSentence" in payload) {
      const text = String((payload.JaSentence as { text?: string }).text ?? "");
      handlers.onJaSentence?.(text);
      return;
    }
    if ("ActionChanged" in payload) {
      const action = String((payload.ActionChanged as { action?: string }).action ?? "none");
      handlers.onActionChanged?.(action);
      return;
    }
    if ("MoodChanged" in payload) {
      const mood = String((payload.MoodChanged as { mood?: string }).mood ?? "Normal");
      handlers.onMoodChanged?.(mood);
      return;
    }
    if ("StreamFinished" in payload) {
      handlers.onStreamFinished?.();
      return;
    }
    if ("Consolidated" in payload) {
      const data = payload.Consolidated as { mood?: string; intimacy?: number };
      handlers.onConsolidated?.(data.mood ?? null, typeof data.intimacy === "number" ? data.intimacy : null);
      return;
    }
    if ("Error" in payload) {
      const text = String((payload.Error as { text?: string }).text ?? "对话发生错误");
      handlers.onDialogueError?.(text);
    }
  });

  const unMultimodal = await safeListen("multimodal-event", (event) => {
    const payload = parsePayload(event.payload);
    if (!payload || typeof payload !== "object") return;

    if ("TtsSynthesized" in payload) {
      const wavPath = String((payload.TtsSynthesized as { wav_path?: string }).wav_path ?? "");
      handlers.onTtsSynthesized?.(wavPath);
      return;
    }
    if ("TtsError" in payload) {
      const text = String((payload.TtsError as { text?: string }).text ?? "语音合成失败");
      handlers.onTtsError?.(text);
      return;
    }
    if ("TtsActivationState" in payload) {
      const state = payload.TtsActivationState as TtsActivationState;
      handlers.onTtsActivationState?.(state);
      return;
    }
    if ("VisionResult" in payload) {
      const summary = String((payload.VisionResult as { summary?: string }).summary ?? "");
      handlers.onVisionResult?.(summary);
      return;
    }
    if ("AsrResult" in payload) {
      const text = String((payload.AsrResult as { text?: string }).text ?? "");
      handlers.onAsrResult?.(text);
    }
  });

  const unUi = await safeListen("ui-event", (event) => {
    const payload = parsePayload(event.payload);
    if (!payload || typeof payload !== "object") return;
    if ("SkinChanged" in payload) {
      const data = payload.SkinChanged as { path?: string; is_preview?: boolean };
      const path = String(data.path ?? "");
      const isPreview = data.is_preview === true;
      handlers.onSkinChanged?.(path, isPreview);
    }
    if ("SkinCacheRefreshed" in payload) {
      const path = String((payload.SkinCacheRefreshed as { path?: string }).path ?? "");
      if (path) handlers.onSkinCacheRefreshed?.(path);
    }
    if ("BrowserOpen" in payload) {
      const data = payload.BrowserOpen as { url?: string; title?: string };
      const url = String(data.url ?? "");
      if (url) {
        void commandBus.openElainaBrowser({
          url,
          title: data.title || "Elaina 观测镜",
        });
      }
    }
    if ("BrowserClose" in payload) {
      void commandBus.closeElainaBrowser();
    }
    if ("WardrobeConflict" in payload) {
      const data = payload.WardrobeConflict as { path?: string; revision?: number };
      const path = String(data.path ?? "");
      if (path) {
        handlers.onWardrobeConflict?.(path);
      }
    }
    if ("CharacterChanged" in payload) {
      const id = String((payload.CharacterChanged as { id?: string }).id ?? "");
      handlers.onCharacterChanged?.(id);
    }
    if ("ExternalProcessCrashed" in payload) {
      const id = String((payload.ExternalProcessCrashed as { id?: string }).id ?? "");
      handlers.onProcessCrashed?.(id);
    }
  });

  const unSemantic = await safeListen("semantic-event", (event) => {
    const payload = parsePayload(event.payload);
    if (!payload || typeof payload !== "object") return;
    handlers.onSemanticEvent?.(payload as unknown as SemanticEventPayload);
  });

  return () => {
    unObject();
    unDialogue();
    unMultimodal();
    unUi();
    unSemantic();
  };
};
