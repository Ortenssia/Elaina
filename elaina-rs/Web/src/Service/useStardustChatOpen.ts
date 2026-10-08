import { useEffect, useRef, useState } from "react";
import { commandBus } from "./commandBus";
import { completeStardustChatOpen, isStardustChatOpenComplete, subscribeStardustChatOpen, takeStardustChatOpen, type StardustChatOpenRequest } from "./stardustChatOpen";
import { stardustWorkspaceOwner } from "./stardustWorkspaceTypes";
import type { StardustChat } from "./useStardustChat";
import type { useStardustAssistants } from "./useStardustAssistants";
import type { StardustChatPurpose } from "./stardustChatTypes";

/** A receipt is acknowledged only after the requested persisted topic is adopted by its owner's view. */
export function useStardustChatOpen(purpose: StardustChatPurpose, spaces: ReturnType<typeof useStardustAssistants>, chat: StardustChat, isBusy: () => boolean) {
  const [opening, setOpening] = useState<StardustChatOpenRequest | null>(null), [error, setError] = useState("");
  const token = useRef(0), attempt = useRef({ switching: false, opened: false, acknowledging: false });
  useEffect(() => {
    const take = () => {
      const request = takeStardustChatOpen(purpose);
      if (!request || (request.requestId && isStardustChatOpenComplete(request.requestId))) return;
      ++token.current; attempt.current = { switching: false, opened: false, acknowledging: false };
      setError(""); setOpening(request);
    };
    take(); const stop = subscribeStardustChatOpen(take);
    return () => { ++token.current; stop(); };
  }, [purpose]);
  useEffect(() => {
    const catalog = spaces.catalog;
    if (!opening || !catalog || error || isBusy()) return;
    const owner = opening.requestId ? opening.assistantId : stardustWorkspaceOwner(opening.assistantId, catalog.assistants.map((item) => item.id));
    if (!catalog.assistants.some((item) => item.id === owner)) { setError("此话题的助手已不存在，请重新读取助手设置后重试。"); return; }
    const life = token.current;
    if (catalog.selectedId !== owner) {
      if (attempt.current.switching) return;
      attempt.current.switching = true;
      void spaces.select(owner).then((ok) => { if (life === token.current && !ok) setError("切换话题助手失败，请重新读取后重试。"); });
      return;
    }
    if (!attempt.current.opened) {
      attempt.current.opened = true;
      chat.open(opening.topicId, opening.exchangeId, opening.responseId);
      if (!opening.requestId) setOpening(null);
      return;
    }
    if (chat.loading || attempt.current.acknowledging) return;
    if (chat.topic?.id !== opening.topicId || chat.topic.purpose !== opening.purpose || chat.topic.assistantId !== owner) {
      setError("尚未读到请求的话题，原请求已保留。请重新读取后重试。"); return;
    }
    const id = opening.requestId!;
    attempt.current.acknowledging = true;
    void commandBus.acknowledgeStardustChatHandoff(id).then(() => {
      completeStardustChatOpen(id);
      if (life === token.current) setOpening(null);
    }).catch((cause) => { if (life === token.current) setError(`话题已打开，但接收确认失败：${String(cause)}`); });
  });
  const retry = async () => {
    const life = ++token.current;
    attempt.current = { switching: false, opened: false, acknowledging: false };
    await spaces.reread();
    if (life === token.current) setError("");
  };
  return { error, retry };
}
