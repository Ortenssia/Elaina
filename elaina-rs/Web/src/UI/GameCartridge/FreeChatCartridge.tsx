import { commandBus, type RpBeat, type RpSessionState } from "../../Service/commandBus";
import { safeListen, type ObjectEventEnvelope } from "../../Service/eventBus";
import {
  isObjectOperationTerminal,
  objectEventMessage,
  objectEventStatus,
} from "../../Service/objectEvents";
import type { GameCartridge } from "./GameCartridge";
import { useEffect, useState } from "react";

const renderBeats = (beats: RpBeat[]) =>
  beats
    .map((beat) => [beat.narrationZh, beat.speechZh].filter(Boolean).join("\n"))
    .filter(Boolean)
    .join("\n");

const renderAlternative = (alternative: RpSessionState["alternatives"][number]) =>
  renderBeats(alternative.beats);

const runTrackedRpTurn = async (send: () => Promise<string>): Promise<RpBeat[]> => {
  let expectedCorrelationId: string | null = null;
  let settled = false;
  const buffered: ObjectEventEnvelope[] = [];
  const beats: RpBeat[] = [];
  let complete: (value: RpBeat[]) => void = () => undefined;
  let fail: (reason: Error) => void = () => undefined;
  const completion = new Promise<RpBeat[]>((resolve, reject) => {
    complete = resolve;
    fail = reject;
  });
  const timeout = window.setTimeout(() => {
    if (!settled) fail(new Error("权威 RP 回复等待超时"));
  }, 60_000);

  const processEvent = (event: ObjectEventEnvelope) => {
    if (settled || event.source !== "engine.dialogue") return;
    if (!expectedCorrelationId) {
      if (buffered.length < 64) buffered.push(event);
      return;
    }
    if (event.correlation_id !== expectedCorrelationId) return;
    const payload = event.payload ?? {};
    if (payload.event === "rp_beat" && payload.beat && typeof payload.beat === "object") {
      beats.push(payload.beat as unknown as RpBeat);
    }
    if (!isObjectOperationTerminal(event)) return;
    settled = true;
    if (objectEventStatus(event) === "finished") {
      if (beats.length === 0) {
        fail(new Error("RP 回复已结束，但没有收到有效 beat"));
      } else {
        complete(beats);
      }
    } else {
      fail(new Error(objectEventMessage(event) || "RP 回复失败"));
    }
  };

  const unlisten = await safeListen<ObjectEventEnvelope>("object-event", (event) => {
    const payload = event.payload;
    if (!payload || typeof payload !== "object") return;
    processEvent(payload);
  });
  try {
    expectedCorrelationId = await send();
    buffered.splice(0).forEach(processEvent);
    return await completion;
  } finally {
    settled = true;
    window.clearTimeout(timeout);
    unlisten();
  }
};

const FreeChatSidebar: GameCartridge["SidebarPanel"] = (props) => {
  const [session, setSession] = useState<RpSessionState | null>(null);
  const [sessionId, setSessionId] = useState("default");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");

  useEffect(() => {
    let active = true;
    void commandBus.getRuntimeConfig()
      .then((config) => config.companion.session_id?.trim() || "default")
      .then(async (configuredSessionId) => {
        const value = await commandBus.getRpSession(configuredSessionId);
        if (active) {
          setSessionId(configuredSessionId);
          setSession(value);
        }
      })
      .catch((error) => { if (active) setMessage(String(error)); });
    return () => { active = false; };
  }, []);

  const selected = session
    ? [...session.alternatives].reverse().find((alternative) => alternative.selected) ?? null
    : null;
  const currentAlternatives = selected && session
    ? session.alternatives.filter((alternative) => alternative.turnId === selected.turnId)
    : [];

  const replaceLatestReply = (text: string) => {
    props.setRoomMessages((messages) => {
      const next = [...messages];
      const index = next.map((item) => item.sender).lastIndexOf("elaina");
      if (index >= 0) next[index] = { ...next[index], text };
      return next;
    });
  };

  const generateAlternative = async () => {
    const latestUser = [...props.roomMessages].reverse().find((item) => item.sender === "user");
    if (!session || !selected || !latestUser || busy) return;
    setBusy(true);
    setMessage("正在生成另一种回应……");
    try {
      const knownIds = new Set(session.alternatives.map((alternative) => alternative.id));
      await runTrackedRpTurn(() =>
        commandBus.sendDialogueTextTracked(latestUser.text, {
          sessionId,
          turnContext: {
            origin: "direct",
            rp: {
              sessionId,
              mode: "roleplay",
              inputMode: "in_character",
              alternativeOfTurnId: selected.turnId,
            },
          },
        }),
      );
      const refreshed = await commandBus.getRpSession(sessionId);
      const generated = [...refreshed.alternatives]
        .reverse()
        .find((candidate) => candidate.turnId === selected.turnId && !knownIds.has(candidate.id));
      if (!generated) throw new Error("RP 候选已完成，但权威会话中没有对应记录");
      const updated = await commandBus.selectRpAlternative(sessionId, generated.id);
      setSession(updated);
      replaceLatestReply(renderAlternative(generated));
      setMessage("已切换到新候选；场景状态已随分支回放。");
    } catch (error) {
      setMessage(`生成候选失败：${String(error)}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="space-y-3 rounded-xl border border-purple-500/25 bg-purple-950/20 p-3.5 text-xs leading-relaxed text-zinc-300">
      <h4 className="border-b border-purple-500/10 pb-1 font-bold text-purple-400">
        权威 RP 会话
      </h4>
      <p>这里与桌宠主对话共用 Rust RP 协议、场景状态、角色卡隔离、世界书预算和即时语音，不再运行前端自建提示词。</p>
      <div className="grid grid-cols-2 gap-2">
        <button
          type="button"
          disabled={!selected || busy}
          onClick={() => void generateAlternative()}
          className="rounded-lg border border-purple-400/30 px-2 py-1.5 disabled:opacity-40"
        >
          另一种回应
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => {
            setBusy(true);
            void commandBus.createRpBranch(sessionId, selected?.turnId)
              .then((updated) => { setSession(updated); setMessage("已从当前状态创建新分支。"); })
              .catch((error) => setMessage(`创建分支失败：${String(error)}`))
              .finally(() => setBusy(false));
          }}
          className="rounded-lg border border-purple-400/30 px-2 py-1.5 disabled:opacity-40"
        >
          创建分支
        </button>
      </div>
      {currentAlternatives.length > 1 && (
        <div className="space-y-1.5 border-t border-purple-500/10 pt-2">
          <div className="font-semibold text-purple-200">本轮候选</div>
          {currentAlternatives.map((alternative, index) => (
            <button
              key={alternative.id}
              type="button"
              disabled={busy || alternative.selected}
              onClick={() => {
                setBusy(true);
                void commandBus.selectRpAlternative(sessionId, alternative.id)
                  .then((updated) => {
                    setSession(updated);
                    replaceLatestReply(renderAlternative(alternative));
                    setMessage(`已选择候选 ${index + 1}。`);
                  })
                  .catch((error) => setMessage(`切换候选失败：${String(error)}`))
                  .finally(() => setBusy(false));
              }}
              className="block w-full rounded border border-white/10 px-2 py-1 text-left disabled:text-purple-300"
            >
              {alternative.selected ? "✓ " : ""}候选 {index + 1} · {renderAlternative(alternative).slice(0, 32)}
            </button>
          ))}
        </div>
      )}
      {message && <p className="text-[10px] text-zinc-400">{message}</p>}
    </div>
  );
};

export const FreeChatCartridge: GameCartridge = {
  id: "free_chat",
  name: "权威 RP 对话",
  icon: "💬",

  onUserMessage: async (text, props) => {
    const sessionId = await commandBus.getRuntimeConfig()
      .then((config) => config.companion.session_id?.trim() || "default")
      .catch(() => "default");
    const userMessage = {
      id: `msg_${Date.now()}_user`,
      sender: "user",
      name: "旅行者",
      emoji: "🎒",
      color: "rgba(255, 255, 255, 0.15)",
      text,
      timestamp: new Date().toISOString(),
    };
    const messages = [...props.roomMessages, userMessage];
    props.setRoomMessages(messages);
    props.setTypingAgent("elaina");
    props.scrollToBottom();

    try {
      const replyBeats = await runTrackedRpTurn(() =>
        commandBus.sendDialogueTextTracked(text, {
          sessionId,
          turnContext: {
            origin: "direct",
            rp: {
              sessionId,
              mode: "roleplay",
              inputMode: "in_character",
            },
          },
        }),
      );
      const reply = renderBeats(replyBeats);
      const authoritativeSession = await commandBus.getRpSession(sessionId).catch(() => null);
      const importedCharacter = authoritativeSession?.importedCards.find(
        (card) => card.reviewed && card.id === authoritativeSession.activeCharacterId,
      );
      props.setRoomMessages([
        ...messages,
        {
          id: `msg_${Date.now()}_elaina`,
          sender: "elaina",
          name: importedCharacter?.name || props.characterPool.elaina?.name || "伊蕾娜",
          emoji: props.characterPool.elaina?.emoji || "🌙",
          color: props.characterPool.elaina?.color || "rgba(168, 85, 247, 0.2)",
          text: reply,
          timestamp: new Date().toISOString(),
        },
      ]);
      props.scrollToBottom();
    } catch (error) {
      props.setRoomMessages([
        ...messages,
        {
          id: `msg_${Date.now()}_system`,
          sender: "system",
          name: "系统",
          emoji: "⚠️",
          color: "rgba(239, 68, 68, 0.18)",
          text: `RP 会话失败：${String(error)}`,
          timestamp: new Date().toISOString(),
        },
      ]);
    } finally {
      props.setTypingAgent(null);
    }
    return true;
  },

  getInputConfig: (props) => ({
    placeholder: props.typingAgent ? "伊蕾娜正在回应……" : "输入角色内言行……",
    disabled: Boolean(props.typingAgent),
  }),

  SidebarPanel: FreeChatSidebar,
};
