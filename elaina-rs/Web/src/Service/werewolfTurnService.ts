import { type CharacterCard } from "../dialogues/agents";
import { type WerewolfState } from "../dialogues/games";
import { type GameMessageTemplate } from "../dialogues/gameModeRegistry";
import { synthesizeSystemPrompt } from "../dialogues/roleplayEngine";
import {
  applyHunterShot,
  checkWerewolfVictory,
  resolveVote,
  type VoteResolution,
  type WerewolfCampVictory,
} from "../dialogues/werewolfRules";
import {
  simulateAiHunter,
  simulateAiSeer,
  simulateAiWitch,
  simulateAiWolves,
  simulateAiGuard,
  type DialogueMessage,
} from "./gameService";

export type WerewolfNightAction = "skip_night" | "inspect" | "kill" | "witch_submit" | "guard";

export interface WerewolfNightActionOptions {
  actionType: WerewolfNightAction;
  targetId: string;
  state: WerewolfState;
  characterPool: Record<string, CharacterCard>;
  fetchAgentResponse: (
    agentId: string,
    customSystemPrompt: string,
    history: DialogueMessage[]
  ) => Promise<string>;
  witchUseSave: boolean;
  witchPoisonTargetId: string | null;
}

export interface WerewolfNightActionResult {
  state: WerewolfState;
  resetWitchControls: boolean;
}

export interface WerewolfVoteActionOptions {
  state: WerewolfState;
  targetId: string;
  characterPool: Record<string, CharacterCard>;
  roomMessages: DialogueMessage[];
  getNamesMap: () => Record<string, string>;
  fetchAgentResponse: WerewolfNightActionOptions["fetchAgentResponse"];
}

export interface WerewolfVoteActionResult {
  voteResult: VoteResolution;
  votes: Record<string, string>;
  tallyMessage: GameMessageTemplate;
  victimName: string;
}

export interface HunterShotResult {
  state: WerewolfState;
  message: GameMessageTemplate;
  victory: WerewolfCampVictory | null;
}

export interface WerewolfDiscussionOptions {
  state: WerewolfState;
  activeAgents: string[];
  currentMessages: DialogueMessage[];
  characterPool: Record<string, CharacterCard>;
  getNamesMap: () => Record<string, string>;
  fetchAgentResponse: WerewolfNightActionOptions["fetchAgentResponse"];
  cleanAgentReply: (rawText: string) => string;
  publishMessages: (messages: DialogueMessage[]) => void;
  publishState: (state: WerewolfState) => void;
  scrollToBottom: () => void;
  onElainaReply: (rawText: string) => void;
}

export interface WerewolfDiscussionResult {
  state: WerewolfState;
  messages: DialogueMessage[];
  votingStarted: boolean;
}

export async function prepareWerewolfWitchNight(
  state: WerewolfState,
  characterPool: Record<string, CharacterCard>,
  fetchAgentResponse: WerewolfNightActionOptions["fetchAgentResponse"]
): Promise<WerewolfState> {
  const victim = await simulateAiWolves(state, characterPool, fetchAgentResponse);
  const inspections = await resolveAiSeerInspections(state, fetchAgentResponse);
  const guardedTarget = await simulateAiGuard(state, fetchAgentResponse);

  return {
    ...state,
    wolfTarget: victim,
    inspections,
    guardedTarget,
    lastGuardedTarget: guardedTarget || state.lastGuardedTarget,
    phase: "night_witch",
  };
}

export function buildWerewolfNightActionMessage(
  options: Omit<WerewolfNightActionOptions, "fetchAgentResponse">
): GameMessageTemplate | null {
  const { actionType, targetId, state, characterPool, witchUseSave, witchPoisonTargetId } = options;

  if (actionType === "inspect") {
    const isWolf = state.roles[targetId] === "狼人";
    const targetName = displayName(targetId, characterPool);
    return {
      sender: "system",
      name: "预言家之镜",
      emoji: "🔍",
      color: "rgba(59, 130, 246, 0.2)",
      text: `🔍 查验玩家 [${targetName}]，其身份是：【${isWolf ? "狼人 🐺" : "好人 🛡️"}】。`,
    };
  }

  if (actionType === "kill") {
    const targetName = displayName(targetId, characterPool);
    return {
      sender: "system",
      name: "狼人袭击",
      emoji: "🐺",
      color: "rgba(239, 68, 68, 0.2)",
      text: `🐺 你们密谋选择在今晚袭击并杀害 [${targetName}]。`,
    };
  }

  if (actionType === "witch_submit") {
    const poisonedTarget = witchPoisonTargetId;
    return {
      sender: "system",
      name: "女巫之瓶",
      emoji: "🧪",
      color: "rgba(139, 92, 246, 0.2)",
      text: `🧪 你完成了今晚的操作：${
        witchUseSave ? "用解药解救了被袭击的玩家" : "未使用解药"
      }；${
        poisonedTarget
          ? `用毒药毒杀了 [${displayName(poisonedTarget, characterPool)}]`
          : "未使用毒药"
      }。`,
    };
  }

  if (actionType === "guard") {
    const targetName = displayName(targetId, characterPool);
    return {
      sender: "system",
      name: "守护之盾",
      emoji: "🛡️",
      color: "rgba(16, 185, 129, 0.2)",
      text: `🛡️ 你们选择在今晚全力守护玩家 [${targetName}]，使其免受袭击。`,
    };
  }

  return null;
}

export async function resolveWerewolfNightAction(
  options: WerewolfNightActionOptions
): Promise<WerewolfNightActionResult> {
  const { actionType, targetId, state, characterPool, fetchAgentResponse } = options;

  if (actionType === "skip_night") {
    const victim = await simulateAiWolves(state, characterPool, fetchAgentResponse);
    const inspections = await resolveAiSeerInspections(state, fetchAgentResponse);
    const guardedTarget = await simulateAiGuard(state, fetchAgentResponse);
    const witchChoice = await resolveAiWitchChoice(state, victim, fetchAgentResponse);

    return {
      state: applyNightActions(state, victim, inspections, witchChoice, guardedTarget),
      resetWitchControls: false,
    };
  }

  if (actionType === "inspect") {
    const victim = await simulateAiWolves(state, characterPool, fetchAgentResponse);
    const inspections = {
      ...state.inspections,
      [targetId]: state.roles[targetId] === "狼人" ? "狼人" : "好人",
    };
    const guardedTarget = await simulateAiGuard(state, fetchAgentResponse);
    const witchChoice = await resolveAiWitchChoice(state, victim, fetchAgentResponse);

    return {
      state: {
        ...applyNightActions(state, victim, inspections, witchChoice, guardedTarget),
        seerInspectTarget: targetId,
        seerInspectResult: buildWerewolfNightActionMessage({
          actionType,
          targetId,
          state,
          characterPool,
          witchUseSave: false,
          witchPoisonTargetId: null,
        })?.text ?? null,
      },
      resetWitchControls: false,
    };
  }

  if (actionType === "kill") {
    const inspections = await resolveAiSeerInspections(state, fetchAgentResponse);
    const guardedTarget = await simulateAiGuard(state, fetchAgentResponse);
    const witchChoice = await resolveAiWitchChoice(state, targetId, fetchAgentResponse);

    return {
      state: applyNightActions(state, targetId, inspections, witchChoice, guardedTarget),
      resetWitchControls: false,
    };
  }

  if (actionType === "guard") {
    const victim = await simulateAiWolves(state, characterPool, fetchAgentResponse);
    const inspections = await resolveAiSeerInspections(state, fetchAgentResponse);
    const witchChoice = await resolveAiWitchChoice(state, victim, fetchAgentResponse);

    return {
      state: applyNightActions(state, victim, inspections, witchChoice, targetId),
      resetWitchControls: false,
    };
  }

  const poisonedTarget = options.witchPoisonTargetId;
  return {
    state: {
      ...state,
      witchSavedTarget: options.witchUseSave ? state.wolfTarget : null,
      witchPoisonedTarget: poisonedTarget,
      witchSaveUsed: state.witchSaveUsed || options.witchUseSave,
      witchPoisonUsed: state.witchPoisonUsed || !!poisonedTarget,
    },
    resetWitchControls: true,
  };
}

export async function resolveWerewolfVoteAction(
  options: WerewolfVoteActionOptions
): Promise<WerewolfVoteActionResult> {
  const votes: Record<string, string> = {};
  if (options.state.alive.user && options.targetId) {
    votes.user = options.targetId;
  }

  const aliveAis = Object.keys(options.state.alive).filter(
    (id) => id !== "user" && options.state.alive[id]
  );

  for (const agentId of aliveAis) {
    votes[agentId] = await resolveAiVote(agentId, options);
  }

  const voteResult = resolveVote(options.state, votes);
  const victimName = voteResult.finalVictimId
    ? displayName(voteResult.finalVictimId, options.characterPool)
    : "无";

  return {
    votes,
    voteResult,
    victimName,
    tallyMessage: buildVoteTallyMessage(votes, voteResult, victimName, options.characterPool),
  };
}

export async function resolveAiHunterShot(
  state: WerewolfState,
  hunterId: string,
  characterPool: Record<string, CharacterCard>,
  fetchAgentResponse: WerewolfNightActionOptions["fetchAgentResponse"],
  reason: "night_death" | "voted_out"
): Promise<HunterShotResult> {
  const shotTarget = await simulateAiHunter(state, hunterId, fetchAgentResponse);
  let nextState = state;
  let text = "";

  if (shotTarget && state.alive[shotTarget]) {
    const shot = applyHunterShot(state, shotTarget);
    nextState = shot.state;
    const hunterName = displayName(hunterId, characterPool);
    const shotName = displayName(shotTarget, characterPool);
    const reasonText =
      reason === "voted_out" ? "被公投放逐，临死前翻牌开枪" : "临死前翻牌开枪";
    text = `\n\n法官 GM: 猎人 [${hunterName}] ${reasonText}，带走了 [${shotName}]！`;
  }

  return {
    state: nextState,
    message: {
      sender: "gm",
      name: "法官 GM",
      emoji: "⚖️",
      color: "rgba(234, 179, 8, 0.25)",
      text,
    },
    victory: checkWerewolfVictory(nextState.alive, nextState.roles),
  };
}

export function resolveUserHunterShot(
  state: WerewolfState,
  targetId: string,
  characterPool: Record<string, CharacterCard>
): HunterShotResult {
  const shot = applyHunterShot(state, targetId);
  const targetName = displayName(targetId, characterPool);

  return {
    state: shot.state,
    message: {
      sender: "system",
      name: "猎人反击",
      emoji: "🎯",
      color: "rgba(245, 158, 11, 0.2)",
      text: `🎯 猎人旅行者 (你) 扣动扳机，开枪带走了 [${targetName}]！`,
    },
    victory: shot.victory,
  };
}

export function buildHunterShootPromptMessage(reason: "night_death" | "voted_out"): GameMessageTemplate {
  return {
    sender: "gm",
    name: "法官 GM",
    emoji: "⚖️",
    color: "rgba(234, 179, 8, 0.25)",
    text:
      reason === "voted_out"
        ? "法官 GM: 猎人旅行者 (你) 被公投票选出局！请在侧边栏选择目标进行开枪反击。"
        : "法官 GM: 猎人旅行者 (你) 昨晚遇害了！请在侧边栏选择目标进行开枪反击。",
  };
}

export function buildWerewolfVictoryMessage(
  victory: WerewolfCampVictory,
  state: WerewolfState,
  characterPool: Record<string, CharacterCard>,
  includeTeams: boolean
): GameMessageTemplate {
  let winText = "";

  if (includeTeams) {
    const wolves = Object.entries(state.roles)
      .filter(([_, role]) => role === "狼人")
      .map(([id]) => displayName(id, characterPool));
    const goods = Object.entries(state.roles)
      .filter(([_, role]) => role !== "狼人")
      .map(([id]) => displayName(id, characterPool));

    winText =
      victory === "good"
        ? `所有狼人（${wolves.join("、")}）已被全部处决！好人阵营（${goods.join("、")}）获得了胜利！🎉`
        : `好人阵营已被屠杀殆尽！狼人阵营（${wolves.join("、")}）获得了胜利！🐺`;
  } else {
    winText =
      victory === "good"
        ? "所有狼人已被处决！好人阵营获得了胜利！🎉"
        : "狼人已屠杀好人阵营！狼人阵营获得了胜利！🐺";
  }

  return {
    sender: "gm",
    name: "法官 GM",
    emoji: "🏆",
    color: "rgba(234, 179, 8, 0.25)",
    text: `【游戏结束】\n法官 GM: ${winText}`,
  };
}

export async function runWerewolfDiscussionUntilPause(
  options: WerewolfDiscussionOptions
): Promise<WerewolfDiscussionResult> {
  let state = options.state;
  let currentMessages = [...options.currentMessages];

  while (true) {
    const aliveSpeakers =
      state.discussionOrder || [...options.activeAgents, "user"].filter((id) => state.alive[id]);
    const turn = state.discussionTurn ?? 0;

    if (turn >= aliveSpeakers.length) {
      state = {
        ...state,
        phase: "day_voting",
      };
      options.publishState(state);
      return {
        state,
        messages: currentMessages,
        votingStarted: true,
      };
    }

    const speakerId = aliveSpeakers[turn];
    if (speakerId === "user") {
      return {
        state,
        messages: currentMessages,
        votingStarted: false,
      };
    }

    const preset = options.characterPool[speakerId];
    if (!preset) {
      state = { ...state, discussionTurn: turn + 1 };
      options.publishState(state);
      continue;
    }

    const sysPrompt = synthesizeSystemPrompt(
      preset,
      "werewolf",
      state,
      speakerId,
      options.getNamesMap()
    );
    const reply = await options.fetchAgentResponse(speakerId, sysPrompt, currentMessages);
    const aiMsg: DialogueMessage = {
      id: `msg_${Date.now()}_${speakerId}`,
      sender: speakerId,
      name: preset.name,
      emoji: preset.emoji,
      color: preset.color,
      text: options.cleanAgentReply(reply),
      timestamp: new Date().toISOString(),
    };

    currentMessages = [...currentMessages, aiMsg];
    options.publishMessages(currentMessages);
    options.scrollToBottom();

    if (speakerId === "elaina") {
      options.onElainaReply(reply);
    }

    await delay(1200);
    state = {
      ...state,
      discussionTurn: turn + 1,
    };
    options.publishState(state);
  }
}

export function buildWerewolfVotingStartMessage(): GameMessageTemplate {
  return {
    sender: "gm",
    name: "法官 GM",
    emoji: "⚖️",
    color: "rgba(234, 179, 8, 0.25)",
    text: "法官 GM: 所有玩家讨论结束，下面进入公投表决阶段。请在右侧控制面板选择你认为可疑的目标进行投票放逐。",
  };
}

async function resolveAiVote(
  agentId: string,
  options: WerewolfVoteActionOptions
): Promise<string> {
  const preset = options.characterPool[agentId];
  const aliveIds = Object.keys(options.state.alive).filter((id) => options.state.alive[id]);
  const allowedTargets = aliveIds.filter((id) => id !== agentId);

  if (allowedTargets.length === 0) {
    return "";
  }

  const allowedNames = allowedTargets
    .map((id) => (id === "user" ? "旅行者 (user)" : `${displayName(id, options.characterPool)} (${id})`))
    .join(", ");
  const basePrompt = preset
    ? synthesizeSystemPrompt(preset, "werewolf", options.state, agentId, options.getNamesMap())
    : "";
  const sysPrompt = `${basePrompt}
【当前表决指令】现在是投票阶段，请基于局势进行决策。你必须在以下候选的存活人中选择一人（绝对不能投给自己 [${agentId}] 或已死的人）：
候选目标：[${allowedNames}]。
你需要在回答中阐述你投票给谁的理由（符合你扮演的性格与立场，15-50字），并且在回答末尾必须严格按照以下精确格式输出你的选择，不要包裹多余的双语：
VOTE: [投票目标ID] (例如 VOTE: [saya] 或 VOTE: [user])`;

  try {
    const reply = await options.fetchAgentResponse(agentId, sysPrompt, options.roomMessages);
    const voteMatch = reply.match(/VOTE:\s*\[?(\w+)\]?/i);
    const votedTarget = (voteMatch ? voteMatch[1].trim() : "").toLowerCase();
    const matchedTarget = allowedTargets.find((id) => id.toLowerCase() === votedTarget);
    if (matchedTarget) {
      return matchedTarget;
    }
  } catch {
    // Fall through to a random valid target.
  }

  return allowedTargets[Math.floor(Math.random() * allowedTargets.length)];
}

function buildVoteTallyMessage(
  votes: Record<string, string>,
  voteResult: VoteResolution,
  victimName: string,
  characterPool: Record<string, CharacterCard>
): GameMessageTemplate {
  let text = "🗳️ 投票统计：\n";
  for (const [voterId, target] of Object.entries(votes)) {
    text += `• ${displayName(voterId, characterPool)} 投给了 -> ${displayName(target, characterPool)}\n`;
  }

  if (voteResult.finalVictimId) {
    text += `\n【公决结果】\n[${victimName}] 获得最高票 (${voteResult.maxVotes} 票) 被放逐出局。`;
  } else {
    text += "\n【公决结果】\n平票且无人获得最高票，本次无人被放逐。";
  }

  return {
    sender: "system",
    name: "法官公决",
    emoji: "⚖️",
    color: "rgba(16, 185, 129, 0.2)",
    text,
  };
}

async function resolveAiSeerInspections(
  state: WerewolfState,
  fetchAgentResponse: WerewolfNightActionOptions["fetchAgentResponse"]
): Promise<Record<string, string> | undefined> {
  const inspection = await simulateAiSeer(state, fetchAgentResponse);
  if (!inspection) return state.inspections;

  return {
    ...state.inspections,
    [inspection.target]: inspection.result,
  };
}

async function resolveAiWitchChoice(
  state: WerewolfState,
  wolfTarget: string,
  fetchAgentResponse: WerewolfNightActionOptions["fetchAgentResponse"]
): Promise<{ save: boolean; poisonTarget: string | null }> {
  const witchId = Object.keys(state.roles).find((id) => state.roles[id] === "女巫");
  if (!witchId || witchId === "user" || !state.alive[witchId]) {
    return { save: false, poisonTarget: null };
  }

  return simulateAiWitch({ ...state, wolfTarget }, fetchAgentResponse);
}

function applyNightActions(
  state: WerewolfState,
  wolfTarget: string,
  inspections: Record<string, string> | undefined,
  witchChoice: { save: boolean; poisonTarget: string | null },
  guardedTarget: string | null
): WerewolfState {
  return {
    ...state,
    wolfTarget,
    inspections,
    witchSavedTarget: witchChoice.save ? wolfTarget : null,
    witchPoisonedTarget: witchChoice.poisonTarget,
    witchSaveUsed: state.witchSaveUsed || witchChoice.save,
    witchPoisonUsed: state.witchPoisonUsed || !!witchChoice.poisonTarget,
    guardedTarget,
    lastGuardedTarget: guardedTarget || state.lastGuardedTarget,
  };
}

function displayName(
  id: string,
  characterPool: Record<string, CharacterCard>
): string {
  if (id === "user") return "旅行者";
  return characterPool[id]?.name ?? id;
}

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}
