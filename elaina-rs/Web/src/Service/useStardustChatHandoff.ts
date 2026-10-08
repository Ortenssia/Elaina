import { useCallback, useEffect, useRef, useState } from "react";
import { commandBus } from "./commandBus";
import { safeListen } from "./eventBus";
import { parseStardustChatHandoff } from "./quickAskTypes";
import { isStardustChatOpenComplete, type StardustChatOpenRequest } from "./stardustChatOpen";

/** Native emits are serialized; retain the latest mailbox receipt until the frame can navigate. */
export function useStardustChatHandoff(blocked: boolean, onOpen: (request: StardustChatOpenRequest) => boolean) {
  const [pending, setPending] = useState<StardustChatOpenRequest | null>(null), [error, setError] = useState("");
  const [connection, setConnection] = useState(0);
  const open = useRef(onOpen), seen = useRef(new Set<string>()), latest = useRef("");
  open.current = onOpen;
  useEffect(() => {
    let disposed = false, unlisten: (() => void) | undefined;
    setError("");
    void safeListen<unknown>("stardust-chat-handoff", (event) => {
      if (disposed) return;
      const request = parseStardustChatHandoff(event.payload);
      if (!request?.requestId) { setError("收到无效的话题打开请求，请从快速提问重新打开。"); return; }
      const id = request.requestId;
      if (isStardustChatOpenComplete(id) || (seen.current.has(id) && latest.current !== id)) return;
      seen.current.add(id); latest.current = id;
      if (seen.current.size > 128) seen.current.delete(seen.current.values().next().value!);
      setPending(request); setError("");
    }).then(async (stop) => {
      if (disposed) { stop(); return; }
      unlisten = stop;
      // Ready must follow successful listener installation so cold-window replay cannot be lost.
      await commandBus.readyStardustChatHandoff();
    }).catch((cause) => { if (!disposed) setError(`话题接收连接失败：${String(cause)}`); });
    return () => { disposed = true; unlisten?.(); };
  }, [connection]);
  useEffect(() => {
    if (!blocked && pending && open.current(pending)) setPending((current) => current === pending ? null : current);
  }, [blocked, pending]);
  const retry = useCallback(() => setConnection((current) => current + 1), []);
  return { error, retry, waiting: !!pending };
}
