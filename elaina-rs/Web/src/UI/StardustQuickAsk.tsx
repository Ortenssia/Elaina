import { useEffect, useRef, useState } from "react";
import { commandBus } from "../Service/commandBus";
import { isDismissKey } from "../Service/companionKeys";
import { useStardustQuickAsk } from "../Service/useStardustQuickAsk";
import { DEFAULT_STARDUST_CHAT_DISPLAY } from "../Service/stardustWorkspaceTypes";
import StardustChatTimeline from "./StardustChatTimeline";
import WindowControls from "./WindowControls";
import { Button } from "./ui/button";
import { Textarea } from "./ui/input";

export default function StardustQuickAsk() {
  const quick = useStardustQuickAsk();
  const composer = useRef<HTMLTextAreaElement | null>(null), closeLock = useRef(false), focusRequested = useRef(true);
  const [closeError, setCloseError] = useState("");
  const close = async () => {
    if (closeLock.current) return;
    closeLock.current = true; setCloseError("");
    try { await commandBus.closeWindow("quick_ask"); }
    catch (error) { setCloseError(`隐藏窗口失败：${String(error)}`); }
    finally { closeLock.current = false; }
  };
  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      if (event.defaultPrevented || !isDismissKey(event)) return;
      event.preventDefault(); void close();
    };
    const focus = () => { focusRequested.current = true; };
    window.addEventListener("keydown", key); window.addEventListener("focus", focus);
    return () => { window.removeEventListener("keydown", key); window.removeEventListener("focus", focus); };
  }, []);
  useEffect(() => {
    if (quick.ready && focusRequested.current && document.hasFocus()) { focusRequested.current = false; composer.current?.focus({ preventScroll: true }); }
  }, [quick.ready]);
  const busy = quick.sending || quick.chat.mutationBusy;
  const streaming = quick.chat.activeResponses.length > 0;
  return <div data-stardust-quick-ask className="flex h-full w-full min-w-0 flex-col overflow-hidden rounded-2xl border border-violet-300/25 bg-[#0b0615] text-zinc-200 pointer-events-auto">
    <header data-tauri-drag-region className="flex shrink-0 items-center justify-between gap-3 border-b border-violet-300/15 bg-gradient-to-r from-[#160a2b] to-[#10091d] px-4 py-3">
      <div className="min-w-0" data-tauri-drag-region><h1 className="font-serif text-base font-semibold text-violet-100" data-tauri-drag-region>快速提问</h1><p className="mt-0.5 truncate text-[11px] text-violet-300/70" data-tauri-drag-region>{quick.selected?.name ?? "先选择提问助手"}</p></div>
      <WindowControls onQuit={close} closeLabel="隐藏快速提问" closeTitle="隐藏窗口（Esc），保留问题和回答" />
    </header>
    <div className="flex min-h-0 flex-1 flex-col">
      {quick.chat.topic?.exchanges.length ? <StardustChatTimeline chat={quick.chat} display={quick.selected?.display ?? DEFAULT_STARDUST_CHAT_DISPLAY} busy={busy} />
        : <div className="flex min-h-0 flex-1 items-center justify-center px-6 py-8 text-center text-sm leading-7 text-zinc-500">每个问题单独保存为话题。<br />在这里快速提问，之后可在工作台继续。</div>}
    </div>
    <div className="shrink-0 space-y-2 border-t border-violet-300/15 bg-[#120a20] p-4">
      <div role="status" aria-live="polite" className="text-xs leading-5 text-violet-200">
        {quick.setupError || quick.selectionError || quick.chat.message || quick.handoffMessage || closeError
          || (quick.pendingSettings && streaming ? "设置已更新，当前回答结束后生效。" : !quick.ready ? "正在准备聊天…" : "Enter 提问 · Shift+Enter 换行 · Esc 隐藏")}
      </div>
      <Textarea ref={composer} aria-label="快速提问内容" value={quick.input} rows={3} placeholder="想问什么？" className="max-h-40 resize-y"
        onChange={(event) => quick.setInput(event.target.value)}
        onKeyDown={(event) => {
          if (event.key !== "Enter" || event.shiftKey || event.ctrlKey || event.metaKey || event.altKey || event.repeat || event.nativeEvent.isComposing || event.nativeEvent.keyCode === 229) return;
          event.preventDefault(); if (!busy && !streaming) void quick.submit();
        }} />
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap gap-2"><Button size="sm" variant="ghost" disabled={quick.refreshing || busy} onClick={() => void quick.refresh()}>重新读取设置</Button>
          <Button size="sm" disabled={busy || quick.handoffBusy || !quick.chat.topic?.exchanges.length} onClick={() => void quick.handoff()}>{quick.handoffBusy ? "正在打开…" : "在工作台打开"}</Button></div>
        {streaming ? <Button size="sm" disabled={quick.chat.cancelling.length > 0} onClick={() => void quick.chat.cancelAll()}>停止回答</Button>
          : <Button size="sm" variant="primary" disabled={!quick.ready || busy || quick.handoffBusy || !quick.input.trim()} onClick={() => void quick.submit()}>{busy ? "正在发送…" : "提问"}</Button>}
      </div>
    </div>
  </div>;
}
