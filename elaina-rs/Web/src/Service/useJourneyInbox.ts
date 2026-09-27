import { useCallback, useEffect, useRef, useState } from "react";
import { listenObjectEvents } from "./eventBus";
import { markJourneyRead, readJourneyInbox, type JourneyPage } from "./lumosHandbook";

/**
 * Persistent offline-journey reminder state.
 *
 * Pages are archived in the Lumos handbook by the runtime, so an unread page
 * survives restarts until the user opens it. The newest unread page is shown.
 */
export function useJourneyInbox(enabled: boolean) {
  const [unread, setUnread] = useState<JourneyPage[]>([]);
  const [characterId, setCharacterId] = useState("");
  const sequence = useRef(0);

  const refresh = useCallback(async () => {
    const current = ++sequence.current;
    try {
      const inbox = await readJourneyInbox();
      if (current !== sequence.current) return;
      setCharacterId(inbox.character_id);
      setUnread(inbox.unread ?? []);
    } catch {
      // The reminder is optional; the handbook keeps every page regardless.
    }
  }, []);

  useEffect(() => {
    if (!enabled) return;
    void refresh();
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listenObjectEvents(event => {
      const payload = event.payload as { event?: string } | undefined;
      if (!disposed && event.source === "runtime.elaina" && payload?.event?.startsWith("handbook_")) void refresh();
    }).then(cleanup => { if (disposed) cleanup(); else unlisten = cleanup; }).catch(() => {});
    return () => { disposed = true; sequence.current++; unlisten?.(); };
  }, [enabled, refresh]);

  const markRead = useCallback(async (id: string) => {
    if (!characterId) return;
    try {
      const inbox = await markJourneyRead(characterId, id);
      sequence.current++;
      setUnread(inbox.unread ?? []);
    } catch {
      // Stay unread; the next open retries.
    }
  }, [characterId]);

  return { latest: unread[0] ?? null, unreadCount: unread.length, markRead, refresh };
}
