import { useEffect, useRef, useState } from "react";
import { commandBus } from "./commandBus";
import { listenObjectEvents } from "./eventBus";
import { parseKnowledgeIndexEvent, parseKnowledgeIndexStatus, type KnowledgeIndexStatus } from "./knowledgeIndex";

/** The semantic index status, kept current by `knowledge_index` events; `null` when the app has no indexer. */
export function useKnowledgeIndex() {
  const [status, setStatus] = useState<KnowledgeIndexStatus | null>(null);
  const [retrying, setRetrying] = useState(false);
  const [error, setError] = useState("");
  const alive = useRef(true), heard = useRef(0);
  useEffect(() => {
    alive.current = true;
    let unlisten: (() => void) | undefined;
    void listenObjectEvents((envelope) => {
      const next = parseKnowledgeIndexEvent(envelope);
      if (next && alive.current) { ++heard.current; setStatus(next); }
    }).then((cleanup) => { if (alive.current) unlisten = cleanup; else cleanup(); })
      .catch((reason) => { if (alive.current) setError(`索引状态的实时更新连接失败：${String(reason)}`); });
    // An event that arrives while the read is in flight is newer than it.
    const before = heard.current;
    void commandBus.getStardustKnowledgeIndex()
      .then((value) => { if (alive.current && heard.current === before) setStatus(parseKnowledgeIndexStatus(value)); })
      .catch(() => { if (alive.current && heard.current === before) setStatus(null); });
    return () => { alive.current = false; unlisten?.(); };
  }, []);
  const retry = async () => {
    setRetrying(true); setError("");
    try {
      const next = parseKnowledgeIndexStatus(await commandBus.retryStardustKnowledgeIndex());
      if (alive.current && next) setStatus(next);
    } catch (reason) { if (alive.current) setError(`重试失败：${String(reason)}`); }
    finally { if (alive.current) setRetrying(false); }
  };
  return { status, retry, retrying, error };
}
