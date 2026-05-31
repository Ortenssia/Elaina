import React from "react";
import { type CharacterCard } from "../dialogues/agents";
import { type TRPGState, type WerewolfState } from "../dialogues/games";
import {
  applyTrpgStateChange,
  parseTrpgStateChange,
  stripTrpgStateChange,
} from "../dialogues/trpgRules";

export interface DialogueMessage {
  id: string;
  sender: string; // "user" | "elaina" | "gm" | "saya" | "amnesia" | "sheila" | "system"
  name: string;
  emoji: string;
  color: string;
  text: string;
  jaText?: string;
  timestamp: string;
}

/**
 * Parses KP's state change syntax [STATE_CHANGE] HP:-2, SAN:-5, ADD:xx, REMOVE:yy
 * and updates the React TRPG state accordingly.
 */
export function parseStateChange(
  text: string,
  setTrpgState: React.Dispatch<React.SetStateAction<TRPGState>>
): string {
  const change = parseTrpgStateChange(text);
  if (!change) return text;

  setTrpgState((prev) => applyTrpgStateChange(prev, change));
  return stripTrpgStateChange(text);
}

/**
 * Simulates AI Wolves choosing a target.
 */
export async function simulateAiWolves(
  state: WerewolfState,
  _characterPool: Record<string, CharacterCard>,
  fetchAgentResponse: (
    agentId: string,
    customSystemPrompt: string,
    history: DialogueMessage[]
  ) => Promise<string>
): Promise<string> {
  const aliveNonWolves = Object.keys(state.alive).filter(
    (id) => state.alive[id] && state.roles[id] !== "狼人"
  );
  if (aliveNonWolves.length === 0) return "user";

  const aliveAiWolves = Object.keys(state.alive).filter(
    (id) => state.alive[id] && state.roles[id] === "狼人" && id !== "user"
  );

  if (aliveAiWolves.length === 0) {
    return aliveNonWolves[Math.floor(Math.random() * aliveNonWolves.length)];
  }

  const wolfDecisionMaker = aliveAiWolves[0];
  const sysPrompt = `你正在扮演狼人杀游戏中的【狼人 🐺】。
你的同伴是：[${aliveAiWolves.join(", ")}]。
当前的存活好人有：[${aliveNonWolves.join(", ")}]。
现在是黑夜，你需要从存活的好人中选择一位今晚杀死。
请以精确的格式输出你的决定，不要输出任何多余的文字，例如：
KILL: [elaina]
或者
KILL: [user]`;

  try {
    const reply = await fetchAgentResponse(wolfDecisionMaker, sysPrompt, []);
    const match = reply.match(/KILL:\s*\[?(\w+)\]?/i);
    const target = match ? match[1].trim() : "";
    if (aliveNonWolves.includes(target)) {
      return target;
    }
  } catch (e) {
    console.warn("AI Wolves simulation failed:", e);
  }

  return aliveNonWolves[Math.floor(Math.random() * aliveNonWolves.length)];
}

/**
 * Simulates AI Seer inspection.
 */
export async function simulateAiSeer(
  state: WerewolfState,
  fetchAgentResponse: (
    agentId: string,
    customSystemPrompt: string,
    history: DialogueMessage[]
  ) => Promise<string>
): Promise<{ target: string; result: "好人" | "狼人" } | null> {
  const seerId = Object.keys(state.roles).find((id) => state.roles[id] === "预言家");
  if (!seerId || seerId === "user" || !state.alive[seerId]) {
    return null;
  }

  const inspectable = Object.keys(state.alive).filter(
    (id) => state.alive[id] && id !== seerId
  );
  if (inspectable.length === 0) return null;

  const sysPrompt = `你正在扮演狼人杀游戏中的【预言家 🔮】。
现在是黑夜，你需要查验一位存活玩家的身份。
存活玩家列表（不含你）：[${inspectable.join(", ")}]。
你已查验过的记录：[${Object.entries(state.inspections || {})
    .map(([id, r]) => `${id}是${r}`)
    .join(", ")}]。
请以精确的格式输出你今晚要查验的目标，不要输出多余文字，例如：
INSPECT: [saya]`;

  try {
    const reply = await fetchAgentResponse(seerId, sysPrompt, []);
    const match = reply.match(/INSPECT:\s*\[?(\w+)\]?/i);
    const target = match ? match[1].trim() : "";
    if (inspectable.includes(target)) {
      const isWolf = state.roles[target] === "狼人";
      return {
        target,
        result: isWolf ? "狼人" : "好人",
      };
    }
  } catch (e) {
    console.warn("AI Seer simulation failed:", e);
  }

  const randomTarget = inspectable[Math.floor(Math.random() * inspectable.length)];
  return {
    target: randomTarget,
    result: state.roles[randomTarget] === "狼人" ? "狼人" : "好人",
  };
}

/**
 * Simulates AI Witch actions.
 */
export async function simulateAiWitch(
  state: WerewolfState,
  fetchAgentResponse: (
    agentId: string,
    customSystemPrompt: string,
    history: DialogueMessage[]
  ) => Promise<string>
): Promise<{ save: boolean; poisonTarget: string | null }> {
  const witchId = Object.keys(state.roles).find((id) => state.roles[id] === "女巫");
  if (!witchId || witchId === "user" || !state.alive[witchId]) {
    return { save: false, poisonTarget: null };
  }

  const alivePlayers = Object.keys(state.alive).filter((id) => state.alive[id]);
  const victim = state.wolfTarget;
  const canSave = !state.witchSaveUsed && victim && state.alive[victim];
  const canPoison = !state.witchPoisonUsed;

  if (!canSave && !canPoison) {
    return { save: false, poisonTarget: null };
  }

  let instructions = `你正在扮演狼人杀游戏中的【女巫 🧪】。你的名字是 ${witchId}。
你拥有一瓶解药（可以救活今晚被狼人杀害的人）和一瓶毒药（可以在夜间毒死一位玩家）。每瓶药只能使用一次。
目前存活玩家：[${alivePlayers.join(", ")}]。
`;

  if (canSave && victim) {
    instructions += `今晚被狼人袭击的玩家是：[${victim}]。你是否要使用解药救他？\n`;
  } else {
    instructions += `今晚你无法使用解药（已被使用或无人被袭）。\n`;
  }

  if (canPoison) {
    instructions += `你可以使用毒药。存活玩家中除你之外的有：[${alivePlayers.filter((id) => id !== witchId).join(", ")}]。\n`;
  } else {
    instructions += `你无法使用毒药（已被使用）。\n`;
  }

  instructions += `请输出你的决定。你的回复必须包含以下格式的代码行，不能有多余的文字：
SAVE: [true/false]
POISON: [target_id/none] (如果不使用毒药，请写 POISON: [none])`;

  try {
    const reply = await fetchAgentResponse(witchId, instructions, []);
    const saveMatch = reply.match(/SAVE:\s*\[?(true|false)\]?/i);
    const poisonMatch = reply.match(/POISON:\s*\[?(\w+|none)\]?/i);

    const save = saveMatch ? saveMatch[1].toLowerCase() === "true" : false;
    let poisonTarget: string | null = poisonMatch ? poisonMatch[1].trim() : "none";
    if (poisonTarget === "none" || !state.alive[poisonTarget] || poisonTarget === witchId) {
      poisonTarget = null;
    }

    return {
      save: canSave ? save : false,
      poisonTarget: canPoison ? poisonTarget : null
    };
  } catch (e) {
    console.warn("AI Witch simulation failed:", e);
  }

  // Fallback
  let save = false;
  if (canSave && victim) {
    if (state.round === 1) {
      save = true;
    } else if (victim === witchId) {
      save = true;
    } else if (Math.random() < 0.6) {
      save = true;
    }
  }
  return { save, poisonTarget: null };
}

/**
 * Simulates AI Hunter action.
 */
export async function simulateAiHunter(
  state: WerewolfState,
  hunterId: string,
  fetchAgentResponse: (
    agentId: string,
    customSystemPrompt: string,
    history: DialogueMessage[]
  ) => Promise<string>
): Promise<string> {
  const aliveTargets = Object.keys(state.alive).filter(
    (id) => state.alive[id] && id !== hunterId
  );
  if (aliveTargets.length === 0) return "";

  const sysPrompt = `你正在扮演狼人杀游戏中的【猎人 🎯】。
你刚刚被淘汰出局了！你在临死前可以开枪带走一名存活玩家。
当前存活的玩家有：[${aliveTargets.join(", ")}]。
请做出你的决定，以精确的格式输出你开枪射击的目标ID，不要输出多余文字：
SHOOT: [target_id] (例如 SHOOT: [saya] 或 SHOOT: [user])`;

  try {
    const reply = await fetchAgentResponse(hunterId, sysPrompt, []);
    const match = reply.match(/SHOOT:\s*\[?(\w+)\]?/i);
    const target = match ? match[1].trim() : "";
    if (aliveTargets.includes(target)) {
      return target;
    }
  } catch (e) {
    console.warn("AI Hunter simulation failed:", e);
  }

  // Fallback
  const wolves = Object.keys(state.roles).filter(
    (id) => state.roles[id] === "狼人" && state.alive[id] && id !== hunterId
  );
  if (wolves.length > 0) {
    return wolves[Math.floor(Math.random() * wolves.length)];
  }
  return aliveTargets[Math.floor(Math.random() * aliveTargets.length)];
}

/**
 * Simulates AI Guard protecting a target.
 */
export async function simulateAiGuard(
  state: WerewolfState,
  fetchAgentResponse: (
    agentId: string,
    customSystemPrompt: string,
    history: DialogueMessage[]
  ) => Promise<string>
): Promise<string | null> {
  const guardId = Object.keys(state.roles).find((id) => state.roles[id] === "守卫");
  if (!guardId || guardId === "user" || !state.alive[guardId]) {
    return null;
  }

  const guardable = Object.keys(state.alive).filter(
    (id) => state.alive[id] && id !== state.lastGuardedTarget
  );
  if (guardable.length === 0) return null;

  const sysPrompt = `你正在扮演狼人杀游戏中的【守卫 🛡️】。
现在是黑夜，你需要选择一名玩家守护，使其免受狼人袭击。你可以守护自己，但绝对不能守护你上一晚守护过的目标。
你上一晚守护的目标是：[${state.lastGuardedTarget || "无"}]。
当前可守护的存活玩家列表：[${guardable.join(", ")}]。
请以精确的格式输出你今晚要守护的目标，不要输出多余文字，例如：
GUARD: [elaina]
或者守护自己：
GUARD: [${guardId}]`;

  try {
    const reply = await fetchAgentResponse(guardId, sysPrompt, []);
    const match = reply.match(/GUARD:\s*\[?(\w+)\]?/i);
    const target = match ? match[1].trim() : "";
    if (guardable.includes(target)) {
      return target;
    }
  } catch (e) {
    console.warn("AI Guard simulation failed:", e);
  }

  // Fallback: Guard self or a random valid player
  if (guardable.includes(guardId) && Math.random() < 0.5) {
    return guardId;
  }
  return guardable[Math.floor(Math.random() * guardable.length)];
}
