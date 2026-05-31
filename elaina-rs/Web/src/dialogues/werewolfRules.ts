import {
  shuffleRolesDynamic,
  type WerewolfPhase,
  type WerewolfState,
} from "./games";

export type WerewolfCampVictory = "good" | "wolves";

export interface NightResolution {
  state: WerewolfState;
  deaths: string[];
  killedByPoison: string | null;
  hunterId: string | null;
  hunterCanShoot: boolean;
  victory: WerewolfCampVictory | null;
}

export interface VoteResolution {
  state: WerewolfState;
  voteTally: Record<string, number>;
  finalVictimId: string;
  maxVotes: number;
  isTie: boolean;
  hunterId: string | null;
  hunterCanShoot: boolean;
  victory: WerewolfCampVictory | null;
}

export function normalizeWerewolfAgents(
  chosenAgentIds: string[],
  playerCount: number
): string[] {
  return chosenAgentIds.slice(0, Math.max(0, playerCount - 1));
}

export function createWerewolfInitialState(
  playerCount: number,
  chosenAgentIds: string[],
  playerRoleChoice: string
): { state: WerewolfState; activeAgents: string[] } {
  const activeAgents = normalizeWerewolfAgents(chosenAgentIds, playerCount);
  const roles = shuffleRolesDynamic(playerCount, activeAgents, playerRoleChoice);
  const alive = Object.fromEntries(
    ["user", ...activeAgents].map((id) => [id, true])
  ) as Record<string, boolean>;

  return {
    activeAgents,
    state: {
      phase: "night_start",
      playerRole: roles.user,
      roles,
      alive,
      wolfTarget: null,
      seerInspectTarget: null,
      seerInspectResult: null,
      votedOut: null,
      round: 1,
      narrativeHistory: ["游戏开始！"],
      inspections: {},
      discussionTurn: 0,
      votes: {},
      witchSaveUsed: false,
      witchPoisonUsed: false,
      witchSavedTarget: null,
      witchPoisonedTarget: null,
      hunterShootUsed: false,
      hunterShotTarget: null,
    },
  };
}

export function alivePlayerIds(state: WerewolfState): string[] {
  return Object.keys(state.alive).filter((id) => state.alive[id]);
}

export function shuffledAliveDiscussionOrder(state: WerewolfState): string[] {
  const shuffled = alivePlayerIds(state);
  for (let i = shuffled.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    const temp = shuffled[i];
    shuffled[i] = shuffled[j];
    shuffled[j] = temp;
  }
  return shuffled;
}

export function enterDayDiscussion(
  state: WerewolfState,
  discussionOrder = shuffledAliveDiscussionOrder(state)
): WerewolfState {
  return {
    ...state,
    phase: "day_discussion",
    discussionTurn: 0,
    discussionOrder,
  };
}

export function beginNextNight(state: WerewolfState): WerewolfState {
  return {
    ...state,
    phase: "night_start",
    round: state.round + 1,
    wolfTarget: null,
    seerInspectTarget: null,
    seerInspectResult: null,
    votedOut: null,
    votes: {},
    discussionTurn: 0,
    discussionOrder: undefined,
    witchSavedTarget: null,
    witchPoisonedTarget: null,
    hunterCanShoot: false,
    hunterNextPhase: undefined,
    guardedTarget: null,
  };
}

export function resolveNight(state: WerewolfState): NightResolution {
  const alive = { ...state.alive };
  
  // Guard + Witch protection conflict rule:
  // If the target is both guarded AND saved by Witch, they DIE (同守同救失效).
  // Otherwise, if they are either guarded OR saved, they survive.
  const guarded = state.guardedTarget;
  const saved = state.witchSavedTarget;
  const attacked = state.wolfTarget;
  
  let killedByWolf: string | null = null;
  if (attacked) {
    if (guarded === attacked && saved === attacked) {
      killedByWolf = attacked; // Conflict: target dies!
    } else if (guarded === attacked || saved === attacked) {
      killedByWolf = null; // Protected: survives!
    } else {
      killedByWolf = attacked; // Unprotected: dies!
    }
  }

  const killedByPoison = state.witchPoisonedTarget ?? null;
  const deaths: string[] = [];

  if (killedByWolf && alive[killedByWolf]) {
    alive[killedByWolf] = false;
    deaths.push(killedByWolf);
  }
  if (killedByPoison && alive[killedByPoison]) {
    alive[killedByPoison] = false;
    deaths.push(killedByPoison);
  }

  const nextState = { ...state, alive };
  const hunterId = findHunterId(state);
  const hunterDiedTonight = Boolean(
    hunterId && state.alive[hunterId] && !alive[hunterId]
  );
  const hunterCanShoot = Boolean(
    hunterId &&
      hunterDiedTonight &&
      hunterId !== killedByPoison &&
      !state.hunterShootUsed
  );

  return {
    state: nextState,
    deaths,
    killedByPoison,
    hunterId,
    hunterCanShoot,
    victory: hunterCanShoot ? null : checkWerewolfVictory(alive, state.roles),
  };
}

export function resolveVote(
  state: WerewolfState,
  votes: Record<string, string>
): VoteResolution {
  const voteTally: Record<string, number> = {};
  for (const target of Object.values(votes)) {
    voteTally[target] = (voteTally[target] || 0) + 1;
  }

  let maxVotes = 0;
  let victimId = "";
  let isTie = false;
  for (const [target, count] of Object.entries(voteTally)) {
    if (count > maxVotes) {
      maxVotes = count;
      victimId = target;
      isTie = false;
    } else if (count === maxVotes) {
      isTie = true;
    }
  }

  const finalVictimId = isTie ? "" : victimId;
  const alive = { ...state.alive };
  if (finalVictimId) {
    alive[finalVictimId] = false;
  }

  const hunterId = findHunterId(state);
  const hunterCanShoot = Boolean(
    hunterId && finalVictimId === hunterId && !state.hunterShootUsed
  );

  return {
    state: {
      ...state,
      alive,
      votedOut: finalVictimId || null,
      votes,
    },
    voteTally,
    finalVictimId,
    maxVotes,
    isTie,
    hunterId,
    hunterCanShoot,
    victory: hunterCanShoot ? null : checkWerewolfVictory(alive, state.roles),
  };
}

export function prepareHunterShoot(
  state: WerewolfState,
  hunterNextPhase: WerewolfPhase
): WerewolfState {
  return {
    ...state,
    phase: "hunter_shoot",
    hunterNextPhase,
    hunterCanShoot: true,
    hunterShootUsed: false,
  };
}

export function applyHunterShot(
  state: WerewolfState,
  targetId: string
): { state: WerewolfState; victory: WerewolfCampVictory | null } {
  const alive = {
    ...state.alive,
    [targetId]: false,
  };
  const nextState = {
    ...state,
    alive,
    hunterShootUsed: true,
    hunterCanShoot: false,
    hunterShotTarget: targetId,
  };

  return {
    state: nextState,
    victory: checkWerewolfVictory(alive, state.roles),
  };
}

export function findHunterId(state: WerewolfState): string | null {
  return Object.keys(state.roles).find((id) => state.roles[id] === "猎人") ?? null;
}

export function checkWerewolfVictory(
  alive: Record<string, boolean>,
  roles: Record<string, string>
): WerewolfCampVictory | null {
  let godsCount = 0;
  let villagersCount = 0;
  let aliveWolves = 0;
  let aliveGods = 0;
  let aliveVillagers = 0;

  for (const [id, role] of Object.entries(roles)) {
    const isAlive = alive[id];
    const isGod = role === "预言家" || role === "女巫" || role === "猎人" || role === "守卫";
    const isVillager = role === "村民";
    const isWolf = role === "狼人";

    if (isWolf) {
      if (isAlive) aliveWolves++;
    } else if (isGod) {
      godsCount++;
      if (isAlive) aliveGods++;
    } else if (isVillager) {
      villagersCount++;
      if (isAlive) aliveVillagers++;
    }
  }

  if (aliveWolves === 0) {
    return "good";
  }

  if (godsCount > 0 && villagersCount > 0) {
    if (aliveGods === 0 || aliveVillagers === 0) {
      return "wolves";
    }
  } else if (aliveGods + aliveVillagers === 0) {
    return "wolves";
  }

  if (aliveWolves >= aliveGods + aliveVillagers) {
    return "wolves";
  }

  return null;
}
