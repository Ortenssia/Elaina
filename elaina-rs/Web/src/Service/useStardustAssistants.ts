import { useCallback, useEffect, useRef, useState } from "react";
import { commandBus, newClientProtocolId } from "./commandBus";
import type { StardustAssistantCatalog, StardustAssistant } from "./stardustWorkspaceTypes";

export function useStardustAssistants(onBusyChange?: (busy: boolean) => void) {
  const [catalog, setCatalog] = useState<StardustAssistantCatalog | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const mounted = useRef(false), generation = useRef(0), read = useRef(0), lock = useRef(false);
  const current = useRef(catalog), busyCallback = useRef(onBusyChange);
  current.current = catalog; busyCallback.current = onBusyChange;
  const reread = useCallback(async () => {
    const version = ++read.current, life = generation.current;
    try {
      const value = await commandBus.getStardustAssistants();
      if (!value || !Number.isSafeInteger(value.revision) || !value.assistants.some((item) => item.id === value.selectedId) || !value.assistants.some((item) => item.id === "default")) throw new Error("助手配置无效，请重新读取。");
      if (mounted.current && life === generation.current && version === read.current) { current.current = value; setCatalog(value); setMessage(""); }
    } catch (error) { if (mounted.current && life === generation.current && version === read.current) setMessage(`助手读取失败：${String(error)}`); }
  }, []);
  useEffect(() => { mounted.current = true; ++generation.current; lock.current = false; setBusy(false); void reread(); return () => { mounted.current = false; ++generation.current; ++read.current; busyCallback.current?.(false); }; }, [reread]);
  const persist = async (next: StardustAssistantCatalog) => {
    if (lock.current || !current.current) return false;
    const expected = current.current.revision, life = generation.current;
    lock.current = true; busyCallback.current?.(true); setBusy(true); setMessage("");
    try {
      const result = await commandBus.saveStardustAssistants(next, expected);
      if (!result || result.revision <= expected || result.selectedId !== next.selectedId || !result.assistants.some((item) => item.id === result.selectedId)) throw new Error("助手保存结果不匹配，请重新读取。");
      if (mounted.current && life === generation.current) { ++read.current; current.current = result; setCatalog(result); setMessage("助手设置已保存。"); }
      return true;
    } catch (error) { if (mounted.current && life === generation.current) setMessage(`保存失败：${String(error)}。请重新读取后再修改。`); return false; }
    finally { if (life === generation.current) { lock.current = false; busyCallback.current?.(false); if (mounted.current) setBusy(false); } }
  };
  const selected = catalog?.assistants.find((item) => item.id === catalog.selectedId) ?? null;
  return {
    catalog, selected, busy, message, reread,
    select: (id: string) => catalog && catalog.assistants.some((item) => item.id === id) ? persist({ ...catalog, selectedId: id }) : Promise.resolve(false),
    update: (draft: StardustAssistant) => catalog ? persist({ ...catalog, assistants: catalog.assistants.map((item) => item.id === draft.id ? draft : item) }) : Promise.resolve(false),
    create: (draft: StardustAssistant) => {
      if (!catalog) return Promise.resolve(false);
      const id = newClientProtocolId("chat_space");
      return persist({ ...catalog, selectedId: id, assistants: [...catalog.assistants, { ...structuredClone(draft), id, revision: 1 }] });
    },
    remove: () => catalog && selected && selected.id !== "default" ? persist({ ...catalog, selectedId: "default", assistants: catalog.assistants.filter((item) => item.id !== selected.id) }) : Promise.resolve(false),
  };
}
