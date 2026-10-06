import { useCallback, useEffect, useRef, useState } from "react";
import { commandBus } from "./commandBus";
import type { StardustMcpServer, StardustMcpServerDraft } from "./stardustMcpTypes";

/** How often the list is read again while a server is connecting. */
const CONNECTING_POLL_MS = 500;

/** The MCP server list and its edits. */
export function useStardustMcpServers() {
  const [servers, setServers] = useState<StardustMcpServer[]>([]);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const alive = useRef(true), reads = useRef(0), lock = useRef(false);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const reload = useCallback(async () => {
    const read = ++reads.current;
    try {
      const list = await commandBus.getStardustMcpServers();
      if (!alive.current || read !== reads.current) return;
      setServers(list);
      if (timer.current) clearTimeout(timer.current);
      timer.current = list.some((server) => server.status.health === "connecting")
        ? setTimeout(() => { timer.current = null; void reload(); }, CONNECTING_POLL_MS) : null;
    } catch (error) {
      if (alive.current && read === reads.current) setMessage(`MCP 服务器读取失败：${String(error)}`);
    } finally {
      if (alive.current && read === reads.current) setLoading(false);
    }
  }, []);
  useEffect(() => {
    alive.current = true;
    void reload();
    return () => {
      alive.current = false;
      ++reads.current;
      if (timer.current) clearTimeout(timer.current);
    };
  }, [reload]);
  const perform = async (action: () => Promise<unknown>, done: string) => {
    if (lock.current) return false;
    lock.current = true;
    setBusy(true);
    setMessage("");
    try {
      await action();
      if (alive.current) setMessage(done);
      await reload();
      return true;
    } catch (error) {
      if (alive.current) setMessage(String(error));
      return false;
    } finally {
      lock.current = false;
      if (alive.current) setBusy(false);
    }
  };
  return {
    servers, loading, busy, message, reload,
    create: (id: string, draft: StardustMcpServerDraft) =>
      perform(() => commandBus.createStardustMcpServer(id, draft), "已添加 MCP 服务器。"),
    save: (server: StardustMcpServer, draft: StardustMcpServerDraft) =>
      perform(() => commandBus.saveStardustMcpServer(server.id, server.revision, draft), draft.enabled ? "已保存 MCP 服务器。" : "已停用 MCP 服务器。"),
    remove: (server: StardustMcpServer) =>
      perform(() => commandBus.deleteStardustMcpServer(server.id, server.revision), "已删除 MCP 服务器。"),
    refresh: (server: StardustMcpServer) =>
      perform(() => commandBus.refreshStardustMcpServer(server.id), "正在重新连接 MCP 服务器。"),
  };
}
