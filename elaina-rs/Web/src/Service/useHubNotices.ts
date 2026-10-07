import { useEffect, useRef } from "react";
import { listenObjectEvents } from "./eventBus";
import { createNoticeQueue, hubNoticeText, parseHubNotice } from "./hubNotices";

/** Announces Coding Hub moments through the companion's notices; keeps no coding state. */
export function useHubNotices(show: (text: string, durationMs?: number) => void) {
  const showRef = useRef(show);
  showRef.current = show;
  useEffect(() => {
    const queue = createNoticeQueue((text, durationMs) => showRef.current(text, durationMs));
    let disposed = false, unlisten: (() => void) | undefined;
    void listenObjectEvents((envelope) => {
      const notice = parseHubNotice(envelope);
      if (notice && !disposed) queue.push(hubNoticeText(notice));
    }).then((cleanup) => { if (disposed) cleanup(); else unlisten = cleanup; })
      .catch((error) => console.warn("Coding Hub notices are unavailable:", error));
    return () => { disposed = true; queue.dispose(); unlisten?.(); };
  }, []);
}
