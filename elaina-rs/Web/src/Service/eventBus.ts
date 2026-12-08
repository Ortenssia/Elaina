import { listen as tauriListen, type EventCallback, type UnlistenFn } from "@tauri-apps/api/event";
import { commandBus } from "./commandBus";
import type { ObjectEventEnvelope } from "./objectEvents";

export type { ObjectEventEnvelope } from "./objectEvents";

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

interface SemanticEventPayload {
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

// ── Shared single-listener multiplexer for "object-event" ────────────────────
const objectEventSubscribers = new Set<(event: ObjectEventEnvelope) => void>();
let sharedObjectEventUnlisten: UnlistenFn | null = null;
let sharedObjectEventPromise: Promise<UnlistenFn> | null = null;

async function ensureSharedObjectEventListener(): Promise<void> {
  if (sharedObjectEventUnlisten) return;
  if (!sharedObjectEventPromise) {
    sharedObjectEventPromise = safeListen<unknown>("object-event", (event) => {
      const payload = parsePayload(event.payload);
      if (!payload || typeof payload !== "object") return;
      if (typeof payload.id !== "string" || typeof payload.source !== "string") return;
      const envelope = payload as unknown as ObjectEventEnvelope;
      for (const subscriber of Array.from(objectEventSubscribers)) {
        try {
          subscriber(envelope);
        } catch (error) {
          console.error("object-event subscriber error:", error);
        }
      }
    }).then((unlisten) => {
      sharedObjectEventUnlisten = unlisten;
      if (objectEventSubscribers.size === 0) {
        sharedObjectEventUnlisten = null;
        sharedObjectEventPromise = null;
        unlisten();
      }
      return unlisten;
    }).catch((error) => {
      sharedObjectEventPromise = null;
      throw error;
    });
  }
  await sharedObjectEventPromise;
}

/**
 * Subscribe to validated object envelopes via one shared Tauri `"object-event"` listener.
 */
export const listenObjectEvents = async (
  handler: (event: ObjectEventEnvelope) => void,
): Promise<UnlistenFn> => {
  objectEventSubscribers.add(handler);
  try {
    await ensureSharedObjectEventListener();
  } catch (error) {
    objectEventSubscribers.delete(handler);
    throw error;
  }

  let disposed = false;
  return () => {
    if (disposed) return;
    disposed = true;
    objectEventSubscribers.delete(handler);
    if (objectEventSubscribers.size === 0 && sharedObjectEventUnlisten) {
      const unlisten = sharedObjectEventUnlisten;
      sharedObjectEventUnlisten = null;
      sharedObjectEventPromise = null;
      unlisten();
    }
  };
};

export const listenForWardrobeConflict = (handler: (path: string) => void) =>
  listenObjectEvents((event) => {
    const payload = event.payload;
    if (payload?.domain !== "ui" || payload?.event !== "wardrobe_conflict") return;
    const path = String(payload.path ?? "");
    if (path) handler(path);
  });

export const listenForSkinChanges = (handler: (path: string, isPreview: boolean) => void) =>
  listenObjectEvents((event) => {
    const payload = event.payload;
    if (payload?.domain !== "ui" || payload?.event !== "skin_changed") return;
    const path = String(payload.path ?? "");
    const isPreview = payload.is_preview === true;
    if (path) handler(path, isPreview);
  });

export const wireCompanionEventBus = async (handlers: CompanionEventBusHandlers) => {
  const unObject = await listenObjectEvents((event) => {
    handlers.onObjectEvent?.(event);

    const payload = event.payload;
    if (payload?.domain !== "ui") return;
    switch (payload.event) {
      case "skin_changed": {
        const path = String(payload.path ?? "");
        handlers.onSkinChanged?.(path, payload.is_preview === true);
        break;
      }
      case "skin_cache_refreshed": {
        const path = String(payload.path ?? "");
        if (path) handlers.onSkinCacheRefreshed?.(path);
        break;
      }
      case "browser_open": {
        const url = String(payload.url ?? "");
        if (url) {
          void commandBus.openElainaBrowser({
            url,
            title: String(payload.title ?? "") || "Elaina 观测镜",
          });
        }
        break;
      }
      case "browser_close":
        void commandBus.closeElainaBrowser();
        break;
      case "wardrobe_conflict": {
        const path = String(payload.path ?? "");
        if (path) handlers.onWardrobeConflict?.(path);
        break;
      }
      case "character_changed": {
        const id = String(payload.id ?? "");
        handlers.onCharacterChanged?.(id);
        break;
      }
      case "external_process_crashed": {
        const id = String(payload.id ?? "");
        handlers.onProcessCrashed?.(id);
        break;
      }
      default:
        break;
    }
  });

  const unSemantic = await safeListen("semantic-event", (event) => {
    const payload = parsePayload(event.payload);
    if (!payload || typeof payload !== "object") return;
    handlers.onSemanticEvent?.(payload as unknown as SemanticEventPayload);
  });

  return () => {
    unObject();
    unSemantic();
  };
};
