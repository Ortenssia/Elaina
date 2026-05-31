import type { GameCartridge } from "./GameCartridge";
import { runFreeChatTurn } from "../../Service/gameTurnService";

function cleanAgentReply(rawText: string): string {
  if (!rawText) return "";
  const zhRegex = /(?:【ZH】|\[ZH\])\s*\n?([\s\S]*?)(?=(?:【[A-Z]+】|\[[A-Z]+\]|$))/gi;
  const matches = [...rawText.matchAll(zhRegex)];
  if (matches.length > 0) {
    return matches.map(m => m[1].trim()).join("\n").trim();
  }
  let cleaned = rawText
    .replace(/(?:【MOOD】|\[MOOD\])[^\n【\[]*\n?/gi, "")
    .replace(/(?:【ACTION】|\[ACTION\])[^\n【\[]*\n?/gi, "")
    .replace(/(?:【JA】|\[JA\])[^\n【\[]*\n?/gi, "")
    .replace(/(?:【ZH】|\[ZH\])/gi, "");
  return cleaned.trim();
}

export const FreeChatCartridge: GameCartridge = {
  id: "free_chat",
  name: "自由群聊",
  icon: "💬",


  onUserMessage: async (text, props) => {
    const updatedMessages = [
      ...props.roomMessages,
      {
        id: `msg_${Date.now()}_user`,
        sender: "user",
        name: "旅行者",
        emoji: "🎒",
        color: "rgba(255, 255, 255, 0.15)",
        text,
        timestamp: new Date().toISOString(),
      },
    ];
    props.setRoomMessages(updatedMessages);
    props.scrollToBottom();

    await runFreeChatTurn({
      userText: text,
      activeAgents: props.activeAgents,
      initialMessages: updatedMessages,
      characterPool: props.characterPool,
      getNamesMap: props.getNamesMap,
      fetchAgentResponse: props.fetchAgentResponse,
      cleanAgentReply,
      publishMessages: props.setRoomMessages,
      scrollToBottom: props.scrollToBottom,
      onElainaReply: props.parseAndVoiceElaina,
    });
    return true;
  },

  getInputConfig: (props) => {
    if (props.typingAgent) {
      return {
        placeholder: `正在等待 ${props.characterPool[props.typingAgent]?.name || props.typingAgent} 发言...`,
        disabled: true,
      };
    }
    return {
      placeholder: "输入你的言论或行动描述...",
      disabled: false,
    };
  },

  SidebarPanel: (props) => {
    return (
      <div className="bg-purple-950/20 border border-purple-500/25 p-3.5 rounded-xl">
        <h4 className="text-xs font-bold text-purple-400 mb-2 border-b border-purple-500/10 pb-1">
          👥 群聊成员管理
        </h4>
        <div className="space-y-2 mt-2">
          {Object.values(props.characterPool).map((preset) => {
            if (preset.id === "gm") return null;
            const isActive = props.activeAgents.includes(preset.id);
            return (
              <div key={preset.id} className="flex justify-between items-center text-zinc-300 text-xs">
                <span className="flex items-center gap-1.5">
                  <span>{preset.emoji}</span>
                  <span className={isActive ? "text-zinc-200 font-medium" : "text-zinc-500"}>
                    {preset.name}
                  </span>
                </span>
                <button
                  onClick={() => {
                    if (preset.id === "elaina") return; // Elaina is required
                    props.setActiveAgents((prev) =>
                      isActive ? prev.filter((id) => id !== preset.id) : [...prev, preset.id]
                    );
                  }}
                  disabled={preset.id === "elaina"}
                  className={`px-2 py-0.5 rounded text-[10px] transition-all ${
                    isActive
                      ? "bg-red-500/20 text-red-400 hover:bg-red-500/30"
                      : "bg-white/5 text-zinc-300 hover:bg-white/10"
                  }`}
                >
                  {isActive ? "请出" : "拉入"}
                </button>
              </div>
            );
          })}
        </div>
      </div>
    );
  },
};
