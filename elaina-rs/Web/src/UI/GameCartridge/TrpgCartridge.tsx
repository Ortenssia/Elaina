import { useState } from "react";
import type { GameCartridge } from "./GameCartridge";
import {
  applyTrpgRollState,
  buildTrpgRollInstruction,
  rollTrpgDice,
} from "../../dialogues/trpgRules";
import { runTrpgTurn } from "../../Service/gameTurnService";
import { parseStateChange } from "../../Service/gameService";
import { playDiceRollSound } from "../../Service/soundEffects";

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

export const TrpgCartridge: GameCartridge = {
  id: "trpg",
  name: "冒险跑团",
  icon: "🎲",

  onRestore: (props, savedState) => {
    props.setGameState(savedState);
  },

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

    await runTrpgTurn({
      activeAgents: props.activeAgents,
      initialMessages: updatedMessages,
      trpgState: props.gameState,
      characterPool: props.characterPool,
      getNamesMap: props.getNamesMap,
      fetchAgentResponse: props.fetchAgentResponse,
      cleanAgentReply,
      publishMessages: props.setRoomMessages,
      scrollToBottom: props.scrollToBottom,
      onElainaReply: props.parseAndVoiceElaina,
      applyGmStateChange: (rawText) => parseStateChange(rawText, props.setGameState),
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
      placeholder: "输入你的探索行动描述...",
      disabled: false,
    };
  },

  SidebarPanel: (props) => {
    const trpgState = props.gameState;
    const [showRulesModal, setShowRulesModal] = useState(false);

    if (!trpgState) return null;

    const handleTrpgRoll = async (diceType: 20 | 100) => {
      if (props.typingAgent) return;
      props.setDiceRolling(true);
      playDiceRollSound();
      void props.playSystemTts("运命のダイスよ、回れ！", "Proud");

      const rollOutcome = rollTrpgDice(diceType);
      props.setGameState((prev: any) => applyTrpgRollState(prev, rollOutcome));

      const rollMsg = {
        id: `msg_${Date.now()}_roll`,
        sender: "system",
        name: "命运之骰",
        emoji: "🎲",
        color: "rgba(239, 68, 68, 0.2)",
        text: rollOutcome.text,
        timestamp: new Date().toISOString(),
      };

      const updatedMessages = [...props.roomMessages, rollMsg];
      props.setRoomMessages(updatedMessages);
      props.scrollToBottom();

      await runTrpgTurn({
        activeAgents: props.activeAgents,
        initialMessages: updatedMessages,
        trpgState: props.gameState,
        gmPromptSuffix: buildTrpgRollInstruction(rollOutcome.text),
        characterPool: props.characterPool,
        getNamesMap: props.getNamesMap,
        fetchAgentResponse: props.fetchAgentResponse,
        cleanAgentReply,
        publishMessages: props.setRoomMessages,
        scrollToBottom: props.scrollToBottom,
        onElainaReply: props.parseAndVoiceElaina,
        applyGmStateChange: (rawText) => parseStateChange(rawText, props.setGameState),
      });
      props.setDiceRolling(false);
    };

    return (
      <div className="flex flex-col gap-4 h-full">
        <div className="bg-amber-950/20 border border-amber-500/25 p-3.5 rounded-xl">
          <h4 className="text-xs font-bold text-amber-400 mb-2.5 flex items-center gap-1.5 border-b border-amber-500/10 pb-1">
            👤 角色状态面板
          </h4>
          <div className="space-y-2">
            <div className="flex justify-between items-center text-xs">
              <span className="text-zinc-400">生命值 (HP)</span>
              <span className="font-bold text-red-400">{trpgState.hp} / 15</span>
            </div>
            <div className="w-full bg-white/5 h-2 rounded-full overflow-hidden">
              <div
                className="bg-red-500 h-full transition-all duration-300"
                style={{ width: `${(trpgState.hp / 15) * 100}%` }}
              ></div>
            </div>

            <div className="flex justify-between items-center text-xs pt-1">
              <span className="text-zinc-400">理智值 (SAN)</span>
              <span className="font-bold text-blue-400">{trpgState.san} / 100</span>
            </div>
            <div className="w-full bg-white/5 h-2 rounded-full overflow-hidden">
              <div
                className="bg-blue-500 h-full transition-all duration-300"
                style={{ width: `${trpgState.san}%` }}
              ></div>
            </div>
          </div>
        </div>

        <button
          onClick={() => {
            setShowRulesModal(true);
          }}
          className="w-full py-2 bg-amber-950/20 border border-amber-500/30 text-amber-300 hover:bg-amber-950/40 rounded-xl text-xs font-semibold transition-all flex items-center justify-center gap-1.5"
        >
          📜 探索规则说明
        </button>

        <div className="bg-white/5 border border-white/10 p-3.5 rounded-xl flex-1 flex flex-col min-h-[160px]">
          <h4 className="text-xs font-bold text-zinc-300 mb-2 border-b border-white/5 pb-1">
            🎒 行囊装备
          </h4>
          <ul className="text-xs text-zinc-400 space-y-1.5 flex-1 overflow-y-auto">
            {(trpgState.inventory || []).map((item: string, index: number) => (
              <li key={index} className="flex items-center gap-1.5">
                <span className="text-zinc-500">•</span>
                <span>{item}</span>
              </li>
            ))}
          </ul>
        </div>

        <div className="space-y-2">
          <button
            onClick={() => handleTrpgRoll(20)}
            disabled={!!props.typingAgent}
            className="w-full py-2.5 bg-gradient-to-r from-amber-600 to-orange-600 hover:from-amber-500 hover:to-orange-500 disabled:opacity-50 text-white rounded-xl text-xs font-bold transition-all shadow-[0_4px_12px_rgba(245,158,11,0.2)]"
          >
            🎲 投掷命运 D20
          </button>
          <button
            onClick={() => handleTrpgRoll(100)}
            disabled={!!props.typingAgent}
            className="w-full py-2.5 bg-white/5 border border-white/10 hover:bg-white/10 disabled:opacity-50 text-zinc-200 rounded-xl text-xs font-medium transition-all"
          >
            🎲 概率判定 D100
          </button>
        </div>

        {/* TRPG Rules Modal */}
        {showRulesModal && (
          <div className="fixed inset-0 bg-black/75 backdrop-blur-md z-50 flex items-center justify-center p-6">
            <div className="bg-slate-900 border border-white/15 rounded-2xl max-w-md w-full p-6 shadow-2xl space-y-4 text-left">
              <h3 className="text-base font-bold text-amber-300 flex items-center gap-2 border-b border-white/10 pb-2.5">
                📜 冒险跑团 - 探索规则说明
              </h3>
              
              <div className="text-xs text-zinc-300 space-y-3 leading-relaxed max-h-[300px] overflow-y-auto pr-1">
                <p>1. <b>判定规则</b>：投掷 D20 骰子进行行动成败判定（15分以上极佳，1分大失败会扣除 2HP/5SAN 并可能触发致命后果）。</p>
                <p>2. <b>概率判定</b>：D100 投掷用于检测百分比运气（5以下极佳，95以上厄运）。</p>
                <p>3. <b>生命值 (HP)</b>：归零时探索失败；可通过探索或使用特定道具回复。</p>
                <p>4. <b>理智值 (SAN)</b>：面对恐怖事物时会进行理智检定，归零时角色将陷入疯狂。</p>
                <p>5. <b>剧情交互</b>：在聊天框输入你的探索指令，KP（主持人）与同伴会即时判定并推进剧情。</p>
              </div>

              <div className="flex justify-end pt-2 border-t border-white/5">
                <button
                  onClick={() => setShowRulesModal(false)}
                  className="px-4 py-2 bg-gradient-to-r from-amber-600 to-orange-600 hover:from-amber-500 hover:to-orange-500 text-white rounded-xl text-xs font-semibold transition-all"
                >
                  我知道了
                </button>
              </div>
            </div>
          </div>
        )}
      </div>
    );
  },
};
