import { useState } from "react";
import type { CartridgeProps, GameCartridge } from "./GameCartridge";
import type { DialogueMessage } from "../DialoguePlatform";
import type { WerewolfState } from "../../dialogues/games";
import {
  beginNextNight,
  enterDayDiscussion,
  prepareHunterShoot,
  resolveNight,
} from "../../dialogues/werewolfRules";
import {
  buildHunterShootPromptMessage,
  buildWerewolfVotingStartMessage,
  buildWerewolfNightActionMessage,
  buildWerewolfVictoryMessage,
  prepareWerewolfWitchNight,
  resolveAiHunterShot,
  resolveUserHunterShot,
  resolveWerewolfNightAction,
  resolveWerewolfVoteAction,
  runWerewolfDiscussionUntilPause,
} from "../../Service/werewolfTurnService";
import {
  playDaybreakSound,
  playNightfallSound,
  playClickSound,
} from "../../Service/soundEffects";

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

const runNextDiscussionTurn = async (
  state: WerewolfState,
  currentMessages: DialogueMessage[],
  props: CartridgeProps
) => {
  const result = await runWerewolfDiscussionUntilPause({
    state,
    activeAgents: props.activeAgents,
    currentMessages,
    characterPool: props.characterPool,
    getNamesMap: props.getNamesMap,
    fetchAgentResponse: props.fetchAgentResponse,
    cleanAgentReply,
    publishMessages: props.setRoomMessages,
    publishState: props.setGameState,
    scrollToBottom: props.scrollToBottom,
    onElainaReply: props.parseAndVoiceElaina,
  });

  if (result.votingStarted) {
    props.setRoomMessages((prev) => [
      ...prev,
      {
        id: `msg_${Date.now()}_voting_start`,
        ...buildWerewolfVotingStartMessage(),
        timestamp: new Date().toISOString(),
      },
    ]);
    props.scrollToBottom();
  }
};

const transitionToDayDiscussion = async (state: WerewolfState, extraAnnouncementText = "", props: CartridgeProps) => {
  const updatedState = enterDayDiscussion(state);
  props.setGameState(updatedState);

  const newGmMsg: DialogueMessage = {
    id: `msg_${Date.now()}_day_ann`,
    sender: "gm",
    name: "法官 GM",
    emoji: "⚖️",
    color: "rgba(234, 179, 8, 0.25)",
    text: `${extraAnnouncementText}\n\n法官 GM: 下面进入自由讨论发言阶段。请各位玩家依次发言。`,
    timestamp: new Date().toISOString(),
  };

  props.setRoomMessages((prev) => [...prev, newGmMsg]);
  props.scrollToBottom();
  void props.playSystemTts("朝になりました。誰が狼なのか、話し合いましょう。", "Normal");

  await runNextDiscussionTurn(updatedState, [...props.roomMessages, newGmMsg], props);
};

const transitionToNextNight = (state: WerewolfState, extraAnnouncementText = "", props: CartridgeProps) => {
  const nextState = beginNextNight(state);
  props.setGameState(nextState);

  props.setTransitionFlash("night");
  playNightfallSound();
  void props.playSystemTts("夜になりました、目を闭じてください。", "Sulking");

  props.setRoomMessages((prev) => [
    ...prev,
    {
      id: `msg_${Date.now()}_round_next`,
      sender: "gm",
      name: "法官 GM",
      emoji: "⚖️",
      color: "rgba(234, 179, 8, 0.25)",
      text: `${extraAnnouncementText}\n\n【夜晚降临】\n法官 GM: 天黑请闭眼！${
        nextState.playerRole === "预言家" ? "请预言家在侧边栏选择对象查验身份。" :
        nextState.playerRole === "狼人" ? "狼人请睁眼，在侧边栏选择袭击目标。" :
        nextState.playerRole === "女巫" ? "女巫请睁眼，在侧边栏选择是否使用解药或毒药。" :
        nextState.playerRole === "守卫" ? "请守卫在侧边栏选择守护对象。" :
        "村民与其它角色请安静等待夜晚结束。"
      }`,
      timestamp: new Date().toISOString(),
    },
  ]);
  props.scrollToBottom();
};

const transitionToDay = async (nextState: WerewolfState, props: CartridgeProps) => {
  playDaybreakSound();
  props.setTransitionFlash("day");

  const night = resolveNight(nextState);

  let announcement = "【天亮了】\n";
  if (night.deaths.length === 0) {
    announcement += "昨晚是平安夜，没有人死亡。";
  } else {
    const names = night.deaths.map(id => id === "user" ? "旅行者" : (props.characterPool[id]?.name ?? id));
    announcement += `昨晚死亡的是：[${names.join("、")}]。`;
  }

  if (night.hunterCanShoot && night.hunterId) {
    if (night.hunterId === "user") {
      const postState = prepareHunterShoot(night.state, "day_discussion");
      props.setGameState(postState);

      const newGmMsg: DialogueMessage = {
        id: `msg_${Date.now()}_day_ann`,
        ...buildHunterShootPromptMessage("night_death"),
        text: `${announcement}\n\n${buildHunterShootPromptMessage("night_death").text}`,
        timestamp: new Date().toISOString(),
      };
      props.setRoomMessages((prev) => [...prev, newGmMsg]);
      props.scrollToBottom();
      return;
    } else {
      const hunterShot = await resolveAiHunterShot(
        night.state,
        night.hunterId,
        props.characterPool,
        props.fetchAgentResponse,
        "night_death"
      );

      if (hunterShot.victory) {
        const finalState = {
          ...hunterShot.state,
          phase: "game_over" as const,
        };
        props.setGameState(finalState);

        const victoryMessage = buildWerewolfVictoryMessage(
          hunterShot.victory,
          hunterShot.state,
          props.characterPool,
          false
        );

        props.setRoomMessages((prev) => [
          ...prev,
          {
            id: `msg_${Date.now()}_day_ann`,
            ...victoryMessage,
            text: `${announcement}${hunterShot.message.text}\n\n${victoryMessage.text}`,
            timestamp: new Date().toISOString(),
          },
        ]);
        props.scrollToBottom();
        return;
      }

      await transitionToDayDiscussion(
        hunterShot.state,
        `${announcement}${hunterShot.message.text}`,
        props
      );
      return;
    }
  }

  if (night.victory) {
    const finalState = {
      ...night.state,
      phase: "game_over" as const,
    };
    props.setGameState(finalState);

    const victoryMessage = buildWerewolfVictoryMessage(
      night.victory,
      night.state,
      props.characterPool,
      false
    );

    props.setRoomMessages((prev) => [
      ...prev,
      {
        id: `msg_${Date.now()}_day_ann`,
        ...victoryMessage,
        text: `${announcement}\n\n${victoryMessage.text}`,
        timestamp: new Date().toISOString(),
      },
    ]);
    props.scrollToBottom();
    return;
  }

  await transitionToDayDiscussion(night.state, announcement, props);
};

export const WerewolfCartridge: GameCartridge = {
  id: "werewolf",
  name: "狼人杀对决",
  icon: "🐺",

  onRestore: (props, savedState) => {
    props.setGameState(savedState);
  },

  onUserMessage: async (text, props) => {
    const werewolfState = props.gameState as WerewolfState;
    if (werewolfState.phase === "day_discussion") {
      const turn = werewolfState.discussionTurn ?? 0;
      const nextState = {
        ...werewolfState,
        discussionTurn: turn + 1,
      };
      props.setGameState(nextState);

      const userMsg: DialogueMessage = {
        id: `msg_${Date.now()}_user`,
        sender: "user",
        name: "旅行者",
        emoji: "🎒",
        color: "rgba(255, 255, 255, 0.15)",
        text,
        timestamp: new Date().toISOString(),
      };
      const updatedMessages = [...props.roomMessages, userMsg];
      props.setRoomMessages(updatedMessages);
      props.scrollToBottom();

      await runNextDiscussionTurn(nextState, updatedMessages, props);
      return true;
    }
    return false;
  },

  getInputConfig: (props) => {
    const werewolfState = props.gameState as WerewolfState;
    if (!werewolfState) return { placeholder: "正在初始化...", disabled: true };

    const order = werewolfState.discussionOrder || [];
    const aliveSpeakers = order.length > 0 ? order : [...props.activeAgents, "user"].filter((id) => werewolfState.alive[id]);
    const turn = werewolfState.discussionTurn ?? 0;
    const currentSpeakerId = aliveSpeakers[turn];
    const isUserTurn = currentSpeakerId === "user";
    const currentSpeakerName = currentSpeakerId === "user" ? "旅行者" : (props.characterPool[currentSpeakerId]?.name || currentSpeakerId);

    if (props.typingAgent) {
      return {
        placeholder: `正在等待 ${props.characterPool[props.typingAgent]?.name || props.typingAgent} 发言...`,
        disabled: true,
      };
    }

    if (werewolfState.phase !== "day_discussion") {
      return {
        placeholder: "当前不是讨论阶段，请使用侧边栏进行行动",
        disabled: true,
      };
    }

    if (!isUserTurn) {
      return {
        placeholder: `当前轮到 [${currentSpeakerName}] 发言，请等待...`,
        disabled: true,
      };
    }

    return {
      placeholder: "轮到你发言了，请在此输入你的辩论发言...",
      disabled: false,
    };
  },

  SidebarPanel: (props) => {
    const werewolfState = props.gameState as WerewolfState;
    const [witchUseSave, setWitchUseSave] = useState<boolean>(false);
    const [witchPoisonTargetId, setWitchPoisonTargetId] = useState<string | null>(null);
    const [showRulesModal, setShowRulesModal] = useState<boolean>(false);

    if (!werewolfState) return null;

    const handleWitchNightStart = async () => {
      const nextState = await prepareWerewolfWitchNight(
        werewolfState,
        props.characterPool,
        props.fetchAgentResponse
      );
      props.setGameState(nextState);
    };

    const handleWerewolfAction = async (
      actionType: "inspect" | "kill" | "vote" | "skip_night" | "witch_submit" | "hunter_shoot" | "guard",
      targetId: string
    ) => {
      if (props.typingAgent) return;

      if (
        actionType === "skip_night" ||
        actionType === "inspect" ||
        actionType === "kill" ||
        actionType === "witch_submit" ||
        actionType === "guard"
      ) {
        const actionMessage = buildWerewolfNightActionMessage({
          actionType,
          targetId,
          state: werewolfState,
          characterPool: props.characterPool,
          witchUseSave,
          witchPoisonTargetId,
        });

        if (actionMessage) {
          props.setRoomMessages((prev) => [
            ...prev,
            {
              id: `msg_${Date.now()}_${actionType}`,
              ...actionMessage,
              timestamp: new Date().toISOString(),
            },
          ]);
          props.scrollToBottom();
        }

        const result = await resolveWerewolfNightAction({
          actionType,
          targetId,
          state: werewolfState,
          characterPool: props.characterPool,
          fetchAgentResponse: props.fetchAgentResponse,
          witchUseSave,
          witchPoisonTargetId,
        });

        if (result.resetWitchControls) {
          setWitchUseSave(false);
          setWitchPoisonTargetId(null);
        }

        await transitionToDay(result.state, props);

      } else if (actionType === "hunter_shoot") {
        const shot = resolveUserHunterShot(werewolfState, targetId, props.characterPool);

        props.setRoomMessages((prev) => [
          ...prev,
          {
            id: `msg_${Date.now()}_hunter_shoot`,
            ...shot.message,
            timestamp: new Date().toISOString(),
          },
        ]);
        props.scrollToBottom();

        if (shot.victory) {
          props.setGameState({
            ...shot.state,
            phase: "game_over" as const,
          });

          const victoryMessage = buildWerewolfVictoryMessage(
            shot.victory,
            shot.state,
            props.characterPool,
            false
          );

          props.setRoomMessages((prev) => [
            ...prev,
            {
              id: `msg_${Date.now()}_over`,
              ...victoryMessage,
              timestamp: new Date().toISOString(),
            },
          ]);
          props.scrollToBottom();
          return;
        }

        const nextPhase = werewolfState.hunterNextPhase || "day_discussion";
        if (nextPhase === "day_discussion") {
          await transitionToDayDiscussion(shot.state, `【天亮了】\n猎人已完成了他的反击射击。`, props);
        } else {
          transitionToNextNight(shot.state, `【夜晚降临】\n猎人已完成了他的反击射击。`, props);
        }

      } else if (actionType === "vote") {
        props.setTypingAgent("gm");
        const voteAction = await resolveWerewolfVoteAction({
          state: werewolfState,
          targetId,
          characterPool: props.characterPool,
          roomMessages: props.roomMessages,
          getNamesMap: props.getNamesMap,
          fetchAgentResponse: props.fetchAgentResponse,
        });
        props.setTypingAgent(null);
        const { voteResult, victimName } = voteAction;
        
        props.setRoomMessages((prev) => [
          ...prev,
          {
            id: `msg_${Date.now()}_vote_result`,
            ...voteAction.tallyMessage,
            timestamp: new Date().toISOString(),
          },
        ]);
        props.scrollToBottom();

        if (voteResult.hunterCanShoot && voteResult.hunterId) {
          if (voteResult.hunterId === "user") {
            const postState = prepareHunterShoot(voteResult.state, "night_start");
            props.setGameState(postState);

            props.setRoomMessages((prev) => [
              ...prev,
              {
                id: `msg_${Date.now()}_hunter_shoot_voted`,
                ...buildHunterShootPromptMessage("voted_out"),
                timestamp: new Date().toISOString(),
              },
            ]);
            props.scrollToBottom();
            return;
          } else {
            const hunterShot = await resolveAiHunterShot(
              voteResult.state,
              voteResult.hunterId,
              props.characterPool,
              props.fetchAgentResponse,
              "voted_out"
            );

            if (hunterShot.victory) {
              props.setGameState({
                ...hunterShot.state,
                phase: "game_over",
              });

              const victoryMessage = buildWerewolfVictoryMessage(
                hunterShot.victory,
                hunterShot.state,
                props.characterPool,
                false
              );

              props.setRoomMessages((prev) => [
                ...prev,
                {
                  id: `msg_${Date.now()}_over`,
                  ...victoryMessage,
                  text: `${victoryMessage.text}${hunterShot.message.text}`,
                  timestamp: new Date().toISOString(),
                },
              ]);
              props.scrollToBottom();
            } else {
              transitionToNextNight(
                hunterShot.state,
                `【放逐完毕】[${victimName}] 已出局。${hunterShot.message.text}`,
                props
              );
            }
            return;
          }
        }
        
        if (voteResult.victory) {
          props.setGameState({
            ...voteResult.state,
            phase: "game_over",
          });
          
          playDaybreakSound();
          void props.playSystemTts(voteResult.victory === "good" ? "私たちの完全胜利ですね！当然です。" : "人狼たちの胜利です！", "Proud");

          const victoryMessage = buildWerewolfVictoryMessage(
            voteResult.victory,
            voteResult.state,
            props.characterPool,
            true
          );

          props.setRoomMessages((prev) => [
            ...prev,
            {
              id: `msg_${Date.now()}_over`,
              ...victoryMessage,
              timestamp: new Date().toISOString(),
            },
          ]);
          props.scrollToBottom();
        } else {
          transitionToNextNight(voteResult.state, `【放逐完毕】[${victimName}] 已被公投放逐出局。`, props);
        }
      }
    };

    return (
      <div className="flex flex-col gap-4 h-full">
        <div className="bg-rose-950/20 border border-rose-500/25 p-3.5 rounded-xl">
          <h4 className="text-xs font-bold text-rose-400 mb-2 border-b border-rose-500/10 pb-1">
            ⚖️ 游戏局势 ({werewolfState.round}天)
          </h4>
          <div className="space-y-2.5 mt-2">
            <div className="text-xs">
              <span className="text-zinc-400">你的身份：</span>
              <span className="font-bold text-blue-400">{werewolfState.playerRole}</span>
            </div>
            <div className="text-xs">
              <span className="text-zinc-400">当前阶段：</span>
              <span className="font-semibold text-amber-300">
                {werewolfState.phase === "night_start" && "入夜闭眼"}
                {werewolfState.phase === "night_wolves" && "狼人谋杀夜"}
                {werewolfState.phase === "night_seer" && "预言家验人"}
                {werewolfState.phase === "night_witch" && "女巫配药夜"}
                {werewolfState.phase === "night_guard" && "守卫守护夜"}
                {werewolfState.phase === "day_announce" && "白昼降临"}
                {werewolfState.phase === "day_discussion" && "玩家全员讨论"}
                {werewolfState.phase === "day_voting" && "全员投票放逐"}
                {werewolfState.phase === "game_over" && "游戏结束"}
              </span>
            </div>

            {werewolfState.playerRole === "预言家" && werewolfState.inspections && Object.keys(werewolfState.inspections).length > 0 && (
              <div className="text-[11px] pt-1.5 border-t border-rose-500/10 space-y-1">
                <div className="text-zinc-400 font-semibold">🔮 查验记录：</div>
                {Object.entries(werewolfState.inspections).map(([id, result]) => (
                  <div key={id} className="text-zinc-300 flex justify-between">
                    <span>{props.characterPool[id]?.name || id}:</span>
                    <span className={result === "狼人" ? "text-rose-400 font-bold" : "text-emerald-400"}>{result}</span>
                  </div>
                ))}
              </div>
            )}

            {werewolfState.playerRole === "女巫" && (
              <div className="text-[11px] pt-1.5 border-t border-rose-500/10 space-y-1">
                <div className="text-zinc-400 font-semibold">🧪 女巫药剂：</div>
                <div className="flex justify-between">
                  <span className="text-zinc-300">解药:</span>
                  <span className={werewolfState.witchSaveUsed ? "text-zinc-500" : "text-emerald-400"}>
                    {werewolfState.witchSaveUsed ? "已使用" : "未使用"}
                  </span>
                </div>
                <div className="flex justify-between">
                  <span className="text-zinc-300">毒药:</span>
                  <span className={werewolfState.witchPoisonUsed ? "text-zinc-500" : "text-purple-400"}>
                    {werewolfState.witchPoisonUsed ? "已使用" : "未使用"}
                  </span>
                </div>
              </div>
            )}

            {werewolfState.playerRole === "守卫" && (
              <div className="text-[11px] pt-1.5 border-t border-rose-500/10 space-y-1">
                <div className="text-zinc-400 font-semibold">🛡️ 守护记录：</div>
                <div className="flex justify-between">
                  <span className="text-zinc-300">上晚守护:</span>
                  <span className="text-emerald-400 font-bold">
                    {werewolfState.lastGuardedTarget ? (werewolfState.lastGuardedTarget === "user" ? "自己" : (props.characterPool[werewolfState.lastGuardedTarget]?.name || werewolfState.lastGuardedTarget)) : "无"}
                  </span>
                </div>
              </div>
            )}

            {werewolfState.playerRole === "猎人" && (
              <div className="text-[11px] pt-1.5 border-t border-rose-500/10 space-y-1">
                <div className="text-zinc-400 font-semibold">🎯 猎枪状态：</div>
                <div className="flex justify-between">
                  <span className="text-zinc-300">子弹:</span>
                  <span className={werewolfState.hunterShootUsed ? "text-zinc-500" : "text-amber-400 font-bold"}>
                    {werewolfState.hunterShootUsed ? "已使用" : "准备就绪"}
                  </span>
                </div>
              </div>
            )}
          </div>
        </div>

        <button
          onClick={() => {
            setShowRulesModal(true);
          }}
          className="w-full py-2 bg-rose-950/20 border border-rose-500/30 text-rose-300 hover:bg-rose-950/40 rounded-xl text-xs font-semibold transition-all flex items-center justify-center gap-1.5"
        >
          📜 狼人杀规则说明
        </button>

        <div className="bg-white/5 border border-white/10 p-3.5 rounded-xl flex-1 flex flex-col">
          <h4 className="text-xs font-bold text-zinc-300 mb-2.5 border-b border-white/5 pb-1">
            👥 存活及投票面板
          </h4>
          <div className="space-y-2 flex-1 overflow-y-auto">
            {Object.entries(werewolfState.alive).map(([id, isAlive]) => {
              const name = id === "user" ? "旅行者 (你)" : (props.characterPool[id]?.name ?? id);
              const emoji = id === "user" ? "🎒" : (props.characterPool[id]?.emoji ?? "👤");
              
              const isDiscussion = werewolfState.phase === "day_discussion";
              const orderIdx = werewolfState.discussionOrder?.indexOf(id) ?? -1;
              const order = werewolfState.discussionOrder || [];
              const aliveSpeakers = order.length > 0 ? order : [...props.activeAgents, "user"].filter((uid) => werewolfState.alive[uid]);
              const currentSpeakerId = aliveSpeakers[werewolfState.discussionTurn ?? 0];
              const isCurrentSpeaker = isDiscussion && id === currentSpeakerId;

              return (
                <div
                  key={id}
                  className={`flex justify-between items-center text-xs p-1 rounded transition-colors ${
                    isCurrentSpeaker ? "bg-amber-500/10 border border-amber-500/20" : ""
                  }`}
                >
                  <span className="flex items-center gap-1.5 font-medium">
                    <span>{emoji}</span>
                    <span className={isAlive ? "text-zinc-200" : "text-zinc-500 line-through"}>
                      {name}
                    </span>
                  </span>

                  <div className="flex items-center gap-1.5">
                    {isDiscussion && isAlive && orderIdx !== -1 && (
                      isCurrentSpeaker ? (
                        <span className="px-1 py-0.5 rounded text-[9px] bg-amber-500/20 text-amber-300 font-bold animate-pulse">
                          🎤 发言中
                        </span>
                      ) : (
                        <span className="px-1 py-0.5 rounded text-[9px] bg-white/5 text-zinc-400">
                          {orderIdx + 1}号位
                        </span>
                      )
                    )}
                    <span className={`px-1.5 py-0.5 rounded text-[10px] ${isAlive ? "bg-emerald-500/20 text-emerald-300" : "bg-red-500/20 text-red-400"}`}>
                      {isAlive ? "存活" : "淘汰"}
                    </span>
                  </div>
                </div>
              );
            })}
          </div>
        </div>

        {/* GAME STAGE ACTIONS */}
        <div className="space-y-2">
          {werewolfState.phase === "night_start" && (
            <>
              {werewolfState.playerRole === "预言家" && (
                <button
                  onClick={() => props.setGameState((prev: any) => ({ ...prev, phase: "night_seer" }))}
                  className="w-full py-2.5 bg-indigo-600 hover:bg-indigo-500 text-white rounded-xl text-xs font-bold transition-all"
                >
                  🔮 开始验人行动
                </button>
              )}
              {werewolfState.playerRole === "狼人" && (
                <button
                  onClick={() => props.setGameState((prev: any) => ({ ...prev, phase: "night_wolves" }))}
                  className="w-full py-2.5 bg-rose-600 hover:bg-rose-500 text-white rounded-xl text-xs font-bold transition-all"
                >
                  🐺 开始杀戮行动
                </button>
              )}
              {werewolfState.playerRole === "女巫" && (
                <button
                  onClick={() => handleWitchNightStart()}
                  className="w-full py-2.5 bg-purple-600 hover:bg-purple-500 text-white rounded-xl text-xs font-bold transition-all"
                >
                  🧪 开始女巫行动
                </button>
              )}
              {werewolfState.playerRole === "守卫" && (
                <button
                  onClick={() => props.setGameState((prev: any) => ({ ...prev, phase: "night_guard" }))}
                  className="w-full py-2.5 bg-emerald-600 hover:bg-emerald-500 text-white rounded-xl text-xs font-bold transition-all"
                >
                  🛡️ 开始守护行动
                </button>
              )}
              {(werewolfState.playerRole === "村民" || werewolfState.playerRole === "猎人") && (
                <button
                  onClick={() => handleWerewolfAction("skip_night", "")}
                  className="w-full py-2.5 bg-zinc-600 hover:bg-zinc-500 text-white rounded-xl text-xs font-bold transition-all"
                >
                  🌅 模拟夜间行动
                </button>
              )}
            </>
          )}

          {werewolfState.phase === "night_seer" && (
            <div className="space-y-1.5">
              <label className="text-[10px] text-zinc-400 font-bold block">选择查验人目标：</label>
              {Object.entries(werewolfState.alive).map(([id, isAlive]) => {
                if (id === "user" || !isAlive) return null;
                return (
                  <button
                    key={id}
                    onClick={() => handleWerewolfAction("inspect", id)}
                    className="w-full py-1.5 bg-white/5 border border-white/10 hover:bg-white/10 text-zinc-300 rounded-lg text-xs transition-all"
                  >
                    查验 {props.characterPool[id]?.name || id}
                  </button>
                );
              })}
            </div>
          )}

          {werewolfState.phase === "night_guard" && (
            <div className="space-y-1.5">
              <label className="text-[10px] text-zinc-400 font-bold block">选择守护目标（不能连续两晚守护同一人）：</label>
              {Object.entries(werewolfState.alive).map(([id, isAlive]) => {
                if (!isAlive || id === werewolfState.lastGuardedTarget) return null;
                return (
                  <button
                    key={id}
                    onClick={() => handleWerewolfAction("guard", id)}
                    className="w-full py-1.5 bg-emerald-950/20 border border-emerald-500/30 hover:bg-emerald-950/40 text-emerald-300 rounded-lg text-xs transition-all font-bold"
                  >
                    守护 {id === "user" ? "旅行者 (你)" : (props.characterPool[id]?.name || id)}
                  </button>
                );
              })}
            </div>
          )}

          {werewolfState.phase === "night_wolves" && (
            <div className="space-y-1.5">
              <label className="text-[10px] text-zinc-400 font-bold block">选择袭击目标：</label>
              {Object.entries(werewolfState.alive).map(([id, isAlive]) => {
                if (id === "user" || !isAlive || werewolfState.roles[id] === "狼人") return null;
                return (
                  <button
                    key={id}
                    onClick={() => handleWerewolfAction("kill", id)}
                    className="w-full py-1.5 bg-red-950/20 border border-red-500/30 hover:bg-red-950/40 text-red-300 rounded-lg text-xs transition-all font-bold"
                  >
                    杀死 {props.characterPool[id]?.name || id}
                  </button>
                );
              })}
            </div>
          )}

          {werewolfState.phase === "night_witch" && (
            <div className="space-y-3.5 p-2 bg-purple-950/15 border border-purple-500/20 rounded-xl">
              <label className="text-xs text-purple-300 font-bold block border-b border-purple-500/10 pb-1">🧪 女巫夜间行动</label>
              
              <div className="space-y-1.5">
                <div className="text-xs text-zinc-300 font-medium">
                  昨晚被袭击的玩家：
                  <span className="font-bold text-rose-400 ml-1">
                    {werewolfState.wolfTarget ? (werewolfState.wolfTarget === "user" ? "旅行者 (你)" : (props.characterPool[werewolfState.wolfTarget]?.name || werewolfState.wolfTarget)) : "无人死亡"}
                  </span>
                </div>
                {werewolfState.witchSaveUsed ? (
                  <div className="text-[10px] text-zinc-500">❌ 你的解药已使用。</div>
                ) : (
                  <div className="flex gap-2 mt-1">
                    <button
                      onClick={() => {
                        setWitchUseSave(true);
                        playClickSound();
                      }}
                      className={`flex-1 py-1 rounded text-[10px] font-bold border transition-all ${
                        witchUseSave
                          ? "bg-emerald-500/20 border-emerald-500 text-emerald-300"
                          : "bg-white/5 border-white/10 text-zinc-400 hover:bg-white/10"
                      }`}
                    >
                      使用解药救人
                    </button>
                    <button
                      onClick={() => {
                        setWitchUseSave(false);
                        playClickSound();
                      }}
                      className={`flex-1 py-1 rounded text-[10px] font-bold border transition-all ${
                        !witchUseSave
                          ? "bg-zinc-500/20 border-zinc-500 text-zinc-300"
                          : "bg-white/5 border-white/10 text-zinc-400 hover:bg-white/10"
                      }`}
                    >
                      不使用解药
                    </button>
                  </div>
                )}
              </div>

              <div className="space-y-1.5 pt-2 border-t border-purple-500/10">
                <div className="text-xs text-zinc-300 font-medium">是否使用毒药毒杀他人：</div>
                {werewolfState.witchPoisonUsed ? (
                  <div className="text-[10px] text-zinc-500">❌ 你的毒药已使用。</div>
                ) : (
                  <select
                    value={witchPoisonTargetId || ""}
                    onChange={(e) => {
                      setWitchPoisonTargetId(e.target.value || null);
                      playClickSound();
                    }}
                    className="w-full bg-zinc-900 border border-white/10 rounded-lg p-1.5 text-xs text-zinc-300"
                  >
                    <option value="">-- 不使用毒药 --</option>
                    {Object.entries(werewolfState.alive)
                      .filter(([id, isAlive]) => isAlive && id !== "user")
                      .map(([id]) => (
                        <option key={id} value={id}>
                          毒杀 {props.characterPool[id]?.name || id}
                        </option>
                      ))}
                  </select>
                )}
              </div>

              <button
                onClick={() => handleWerewolfAction("witch_submit", "")}
                className="w-full py-2 bg-gradient-to-r from-purple-600 to-indigo-600 hover:from-purple-500 hover:to-indigo-500 text-white rounded-xl text-xs font-bold transition-all mt-2"
              >
                完成行动并天亮
              </button>
            </div>
          )}

          {werewolfState.phase === "hunter_shoot" && (
            <div className="space-y-2 p-2 bg-amber-950/15 border border-amber-500/20 rounded-xl">
              <label className="text-xs text-amber-300 font-bold block border-b border-amber-500/10 pb-1">🎯 猎人临死反击</label>
              <p className="text-[10px] text-zinc-400">你已被淘汰！你可以扣动扳机射杀一名存活的玩家。</p>
              <div className="space-y-1.5 max-h-[150px] overflow-y-auto mt-1">
                {Object.entries(werewolfState.alive)
                  .filter(([id, isAlive]) => isAlive && id !== "user")
                  .map(([id]) => (
                    <button
                      key={id}
                      onClick={() => handleWerewolfAction("hunter_shoot", id)}
                      className="w-full py-1.5 bg-amber-600/30 border border-amber-500/40 hover:bg-amber-600/50 text-amber-200 rounded-lg text-xs transition-all font-bold"
                    >
                      开枪射杀 {props.characterPool[id]?.name || id}
                    </button>
                  ))}
              </div>
            </div>
          )}

          {werewolfState.phase === "day_voting" && (
            <div className="space-y-1.5">
              {werewolfState.alive.user ? (
                <>
                  <label className="text-[10px] text-zinc-400 font-bold block">选择放逐目标：</label>
                  {Object.entries(werewolfState.alive).map(([id, isAlive]) => {
                    if (id === "user" || !isAlive) return null;
                    return (
                      <button
                        key={id}
                        onClick={() => handleWerewolfAction("vote", id)}
                        className="w-full py-1.5 bg-rose-600/30 border border-rose-500/40 hover:bg-rose-600/50 text-rose-200 rounded-lg text-xs transition-all font-bold"
                      >
                        公投 {props.characterPool[id]?.name || id}
                      </button>
                    );
                  })}
                </>
              ) : (
                <button
                  onClick={() => handleWerewolfAction("vote", "")}
                  className="w-full py-2.5 bg-zinc-700 hover:bg-zinc-600 text-zinc-200 rounded-xl text-xs font-bold transition-all"
                >
                  🗳️ 观看大家投票
                </button>
              )}
            </div>
          )}

          {werewolfState.phase === "game_over" && (
            <div className="text-xs text-center py-2 text-zinc-400">游戏已结束</div>
          )}
        </div>

        {/* Game Rules Modal */}
        {showRulesModal && (
          <div className="fixed inset-0 bg-black/75 backdrop-blur-md z-50 flex items-center justify-center p-6">
            <div className="bg-slate-900 border border-white/15 rounded-2xl max-w-md w-full p-6 shadow-2xl space-y-4 text-left">
              <h3 className="text-base font-bold text-rose-400 flex items-center gap-2 border-b border-white/10 pb-2.5">
                🐺 狼人杀对决 - 游戏规则说明
              </h3>
              
              <div className="text-xs text-zinc-300 space-y-3 leading-relaxed max-h-[300px] overflow-y-auto pr-1">
                <p>1. <b>游戏目标</b>：好人阵营（村民、预言家）需要找出并处决所有狼人；狼人阵营需要杀死或投票淘汰所有好人。</p>
                <p>2. <b>日夜交替</b>：夜晚时狼人可以行凶，预言家可以查验一名玩家身份（好人或狼人）。白天时大家轮流发言，随后进行投票放逐。</p>
                <p>3. <b>发言轮次</b>：白昼讨论的发言轮次是随机的。发言期间，只能在自己的发言轮次进行聊天，其他玩家需保持安静。</p>
                <p>4. <b>投票放逐</b>：在白天投票环节，所有存活玩家投出最怀疑的人。得票最多的人将被放逐出局（平票则无人出局）。如果已被淘汰，可以作为旁观者推动局势。</p>
              </div>

              <div className="flex justify-end pt-2 border-t border-white/5">
                <button
                  onClick={() => setShowRulesModal(false)}
                  className="px-4 py-2 bg-gradient-to-r from-rose-600 to-orange-600 hover:from-rose-500 hover:to-orange-500 text-white rounded-xl text-xs font-semibold transition-all"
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
