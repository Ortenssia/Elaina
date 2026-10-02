import { useCallback, useEffect, useRef, useState } from "react";
import { commandBus, newClientProtocolId } from "./commandBus";
import type { StardustChatWorkspaceCatalog, StardustChatWorkspaceSettings } from "./stardustWorkspaceTypes";

export function useStardustChatWorkspaces(onBusyChange?: (busy: boolean) => void) {
  const [catalog, setCatalog] = useState<StardustChatWorkspaceCatalog | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const mounted = useRef(false), generation = useRef(0), read = useRef(0), lock = useRef(false);
  const current = useRef(catalog), busyCallback = useRef(onBusyChange);
  current.current = catalog; busyCallback.current = onBusyChange;
  const reread = useCallback(async () => {
    const version = ++read.current, life = generation.current;
    try {
      const value = await commandBus.getStardustChatWorkspaces();
      if (!value || !Number.isSafeInteger(value.revision) || !value.workspaces.some((item) => item.id === value.selectedId) || !value.workspaces.some((item) => item.id === "default")) throw new Error("聊天区配置无效，请重新读取。");
      if (mounted.current && life === generation.current && version === read.current) { current.current = value; setCatalog(value); setMessage(""); }
    } catch (error) { if (mounted.current && life === generation.current && version === read.current) setMessage(`聊天区读取失败：${String(error)}`); }
  }, []);
  useEffect(() => { mounted.current = true; ++generation.current; lock.current = false; setBusy(false); void reread(); return () => { mounted.current = false; ++generation.current; ++read.current; busyCallback.current?.(false); }; }, [reread]);
  const persist = async (next: StardustChatWorkspaceCatalog) => {
    if (lock.current || !current.current) return false;
    const expected = current.current.revision, life = generation.current;
    lock.current = true; busyCallback.current?.(true); setBusy(true); setMessage("");
    try {
      const result = await commandBus.saveStardustChatWorkspaces(next, expected);
      if (!result || result.revision <= expected || result.selectedId !== next.selectedId || !result.workspaces.some((item) => item.id === result.selectedId)) throw new Error("聊天区保存结果不匹配，请重新读取。");
      if (mounted.current && life === generation.current) { ++read.current; current.current = result; setCatalog(result); setMessage("聊天区设置已保存。"); }
      return true;
    } catch (error) { if (mounted.current && life === generation.current) setMessage(`保存失败：${String(error)}。请重新读取后再修改。`); return false; }
    finally { if (life === generation.current) { lock.current = false; busyCallback.current?.(false); if (mounted.current) setBusy(false); } }
  };
  const selected = catalog?.workspaces.find((item) => item.id === catalog.selectedId) ?? null;
  return {
    catalog, selected, busy, message, reread,
    select: (id: string) => catalog && catalog.workspaces.some((item) => item.id === id) ? persist({ ...catalog, selectedId: id }) : Promise.resolve(false),
    update: (draft: StardustChatWorkspaceSettings) => catalog ? persist({ ...catalog, workspaces: catalog.workspaces.map((item) => item.id === draft.id ? draft : item) }) : Promise.resolve(false),
    create: (draft: StardustChatWorkspaceSettings) => {
      if (!catalog) return Promise.resolve(false);
      const id = newClientProtocolId("chat_space");
      return persist({ ...catalog, selectedId: id, workspaces: [...catalog.workspaces, { ...structuredClone(draft), id, revision: 1 }] });
    },
    remove: () => catalog && selected && selected.id !== "default" ? persist({ ...catalog, selectedId: "default", workspaces: catalog.workspaces.filter((item) => item.id !== selected.id) }) : Promise.resolve(false),
  };
}
