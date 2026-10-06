import { useCallback, useEffect, useRef, useState } from "react";
import { Virtuoso, type VirtuosoHandle } from "react-virtuoso";
import type { StardustChat } from "../Service/useStardustChat";
import type { StardustChatDisplay } from "../Service/stardustWorkspaceTypes";
import StardustChatExchange from "./StardustChatExchange";

/** How close to the end still counts as reading the end, in pixels. */
const END_SLACK = 8;

/**
 * The active path of the open topic, virtualized. It opens at the end and
 * follows new output only while the reader is already at the bottom.
 */
export default function StardustChatTimeline({ chat, display, busy }: { chat: StardustChat; display: StardustChatDisplay; busy: boolean }) {
  const width = display.contentWidth === "comfortable" ? "max-w-[760px]" : display.contentWidth === "wide" ? "max-w-6xl" : "w-full";
  const frame = useRef<HTMLDivElement | null>(null);
  const list = useRef<VirtuosoHandle | null>(null);
  const scroller = useRef<HTMLElement | null>(null);
  // Where the reader was while the view was visible.
  const place = useRef({ atEnd: true, first: 0 });
  const visible = () => (frame.current?.clientHeight ?? 0) > 0;
  const record = useCallback(() => {
    const element = scroller.current;
    if (element && visible()) place.current.atEnd = element.scrollHeight - element.scrollTop - element.clientHeight < END_SLACK;
  }, []);
  const attach = useCallback((element: HTMLElement | Window | null) => {
    scroller.current?.removeEventListener("scroll", record);
    scroller.current = element instanceof HTMLElement ? element : null;
    scroller.current?.addEventListener("scroll", record, { passive: true });
  }, [record]);

  // A message opened from search is scrolled to and marked for a moment.
  const [marked, setMarked] = useState<string | null>(null);
  useEffect(() => {
    const target = chat.focus;
    const index = target ? chat.path.findIndex((exchange) => exchange.id === target.exchangeId) : -1;
    if (!target || index < 0) return;
    const reveal = () => list.current?.scrollToIndex({ index, align: "center" });
    reveal();
    // Again after the list settles, in case it was still placing its first items.
    const settle = setTimeout(reveal, 150);
    setMarked(target.exchangeId);
    const clear = setTimeout(() => setMarked(null), 2400);
    return () => { clearTimeout(settle); clearTimeout(clear); };
  }, [chat.focus]);

  // A kept-alive view is hidden with display: none, which drops the scroll
  // offset; showing it again returns the reader to the end or to their step.
  useEffect(() => {
    const element = frame.current;
    if (!element) return;
    let hidden = !visible();
    const observer = new ResizeObserver(() => {
      const nowHidden = !visible();
      if (hidden && !nowHidden) {
        const { atEnd, first } = place.current;
        list.current?.scrollToIndex(atEnd ? { index: "LAST", align: "end" } : { index: first, align: "start" });
      }
      hidden = nowHidden;
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  return <div ref={frame} className="flex min-h-0 flex-1 flex-col">
    <Virtuoso
      key={chat.topic?.id}
      ref={list}
      scrollerRef={attach}
      data={chat.path}
      aria-label="对话"
      data-stardust-timeline
      data-stardust-chat-width={display.contentWidth}
      className="min-h-0 flex-1"
      initialTopMostItemIndex={{ index: "LAST", align: "end" }}
      followOutput={(atBottom) => (atBottom ? "auto" : false)}
      rangeChanged={({ startIndex }) => { if (visible()) place.current.first = startIndex; }}
      increaseViewportBy={{ top: 800, bottom: 400 }}
      computeItemKey={(_, exchange) => exchange.id}
      itemContent={(index, exchange) => <div data-stardust-marked={marked === exchange.id ? "true" : undefined}
        className={`mx-auto px-5 pb-8 ${index === 0 ? "pt-5" : ""} ${width} ${marked === exchange.id ? "rounded-panel ring-2 ring-gold/40 ring-offset-4 ring-offset-transparent transition-shadow" : ""}`}>
        <StardustChatExchange chat={chat} exchange={exchange} display={display} busy={busy} />
      </div>}
    />
  </div>;
}
