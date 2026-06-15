import { useEffect, useMemo, useRef, useState } from "react";
import type { RendererProps } from "./StardustActivityPanel";
import activityProtocol from "../Service/activityProtocol";

type Role = "wolf" | "seer" | "witch" | "hunter" | "guard" | "villager";
type Phase = "night" | "day_vote" | "hunter_shot" | "finished";

interface WerewolfProjection {
  variant: string;
  phase: Phase;
  round: number;
  user: {
    id: string;
    role: Role | null;
    alive: boolean;
    team: string | null;
  };
  players: Array<{ id: string; alive: boolean; role: Role | null }>;
  known_wolves: string[];
  inspections: Record<string, Role>;
  witch: { save_available: boolean; poison_available: boolean } | null;
  night_victim: string | null;
  guard: { last_guarded_target: string | null } | null;
  pending_hunter: boolean;
  last_deaths: string[];
  last_vote_tally: Record<string, number>;
  winner: string | null;
  pending_night_actions: string[];
  pending_votes: string[];
}

const roleLabels: Record<Role, string> = {
  wolf: "狼人",
  seer: "预言家",
  witch: "女巫",
  hunter: "猎人",
  guard: "守卫",
  villager: "村民",
};

const phaseLabels: Record<Phase, string> = {
  night: "夜间行动",
  day_vote: "白天投票",
  hunter_shot: "猎人开枪",
  finished: "对局结束",
};

const phaseHints: Record<Phase, string> = {
  night: "选择并提交你的夜间能力。其他角色的行动由权威规则同时结算。",
  day_vote: "从仍存活的玩家中选择一人进行放逐投票。",
  hunter_shot: "你已出局，但仍可带走一名存活玩家。",
  finished: "对局已经结束，全部身份已公开。",
};

const playerLabels: Record<string, string> = {
  user: "旅行者",
  elaina: "伊蕾娜",
  saya: "沙耶",
  amnesia: "艾姆妮西亚",
  sheila: "席拉",
  fran: "芙兰",
  mina: "米娜",
};

const roleVisuals: Record<Role, { icon: string; tone: string; card: string }> = {
  wolf: {
    icon: "🐺",
    tone: "border-rose-300/30 bg-rose-400/10 text-rose-100",
    card: "from-rose-950/50 to-red-950/20",
  },
  seer: {
    icon: "🔮",
    tone: "border-blue-300/30 bg-blue-400/10 text-blue-100",
    card: "from-blue-950/50 to-indigo-950/20",
  },
  witch: {
    icon: "🧪",
    tone: "border-fuchsia-300/30 bg-fuchsia-400/10 text-fuchsia-100",
    card: "from-fuchsia-950/50 to-purple-950/20",
  },
  hunter: {
    icon: "🎯",
    tone: "border-amber-300/30 bg-amber-400/10 text-amber-100",
    card: "from-amber-950/50 to-orange-950/20",
  },
  guard: {
    icon: "🛡",
    tone: "border-emerald-300/30 bg-emerald-400/10 text-emerald-100",
    card: "from-emerald-950/50 to-teal-950/20",
  },
  villager: {
    icon: "🏠",
    tone: "border-zinc-300/20 bg-zinc-400/10 text-zinc-100",
    card: "from-zinc-900/60 to-slate-950/20",
  },
};

function isProjection(value: unknown): value is WerewolfProjection {
  return typeof value === "object" && value !== null && Array.isArray((value as WerewolfProjection).players);
}


function useWerewolfBotController(
  instanceId: string,
  state: WerewolfProjection | null,
  activeWindow: any,
  submitAction: (schemaId: string, payload: Record<string, unknown>, actorId?: string) => Promise<void>,
  fetchAgentResponse?: (agentId: string, prompt: string, history: any[]) => Promise<string>
) {
  const processingBots = useRef<Set<string>>(new Set());

  useEffect(() => {
    if (!state || !activeWindow || !fetchAgentResponse || state.phase === "finished") return;

    const requiredBots = activeWindow.participants.filter((p: string) => {
      if (p === "user") return false;
      if (state.phase === "night" && state.pending_night_actions?.includes(p)) return false;
      if (state.phase === "day_vote" && state.pending_votes?.includes(p)) return false;
      return true;
    });

    if (requiredBots.length === 0) return;

    for (const bot of requiredBots) {
      if (processingBots.current.has(bot)) continue;
      processingBots.current.add(bot);
      (async () => {
        try {
          const botView = await activityProtocol.getActivityView(instanceId, bot);
          if (!botView) return;
          const proj = botView.cartridge_projection as WerewolfProjection;
          let schemaId = "";
          let payload: any = {};
          if (state.phase === "night") {
            schemaId = "night_action";
            const botRole = proj.user.role;
            if (botRole === "wolf") {
                const targets = proj.players.filter(p => p.alive && p.id !== bot && !proj.known_wolves.includes(p.id));
                const targetId = targets[Math.floor(Math.random() * targets.length)]?.id;
                if (targetId) payload = { target: targetId };
            } else if (botRole === "seer") {
                const targets = proj.players.filter(p => p.alive && p.id !== bot);
                const targetId = targets[Math.floor(Math.random() * targets.length)]?.id;
                if (targetId) payload = { target: targetId };
            } else if (botRole === "guard") {
                const targets = proj.players.filter(p => p.alive && p.id !== proj.guard?.last_guarded_target);
                const targetId = targets[Math.floor(Math.random() * targets.length)]?.id;
                if (targetId) payload = { target: targetId };
            } else if (botRole === "witch") {
                // simple witch logic: save if possible, no poison
                payload = { save: proj.witch?.save_available && proj.night_victim !== null };
            }
          } else if (state.phase === "day_vote") {
            schemaId = "vote";
            const targets = proj.players.filter(p => p.alive && p.id !== bot);
            const prompt = `你是星辰之屑角色 [${bot}]。现在是白天投票阶段。
存活玩家: ${targets.map(t => t.id).join(', ')}。
请输出你想放逐的玩家ID，只需要输出ID本身（比如 user 或者 elaina），不要包含任何其他字符。`;
            const llmTarget = await fetchAgentResponse(bot, prompt, []);
            const valid = targets.find(t => t.id.toLowerCase() === llmTarget.trim().toLowerCase());
            payload = { target: valid ? valid.id : targets[Math.floor(Math.random() * targets.length)].id };
          } else if (state.phase === "hunter_shot") {
            schemaId = "hunter_shoot";
            const targets = proj.players.filter(p => p.alive);
            payload = { target: targets[Math.floor(Math.random() * targets.length)]?.id };
          }
          if (schemaId) {
             await submitAction(schemaId, payload, bot);
          }
        } catch (e) {
             console.error("Bot controller error for", bot, e);
        } finally {
          processingBots.current.delete(bot);
        }
      })();
    }
  }, [state?.phase, state?.round, state?.pending_night_actions?.length, state?.pending_votes?.length, activeWindow, fetchAgentResponse, submitAction, instanceId]);
}

export function WerewolfActivityRenderer({
  instanceId,
  schemas,
  projection,
  submitAction,
  recentEvents,
  activeWindow,
  fetchAgentResponse,
}: RendererProps) {
  const [target, setTarget] = useState("");
  const [save, setSave] = useState(false);
  const [poisonTarget, setPoisonTarget] = useState("");
  const [submitting, setSubmitting] = useState(false);


  const state = isProjection(projection) ? projection : null;
  const legal = useMemo(() => new Set(schemas.map((schema) => schema.id)), [schemas]);

  useWerewolfBotController(instanceId, state, activeWindow, submitAction, fetchAgentResponse);


  useEffect(() => {
    setTarget("");
    setPoisonTarget("");
    setSave(false);
  }, [state?.phase, state?.round]);

  if (!state) {
    return <div className="text-sm text-rose-300">无法读取狼人杀参与者投影。</div>;
  }

  const role = state.user.role;
  const living = state.players.filter((player) => player.alive);
  const targetOptions = living.filter((player) => {
    if (role === "guard") {
      return player.id !== state.guard?.last_guarded_target;
    }
    if (player.id === state.user.id) return false;
    if (role === "wolf" && state.known_wolves.includes(player.id)) return false;
    return true;
  });

  const perform = async (schemaId: string, payload: Record<string, unknown>) => {
    setSubmitting(true);
    try {
      await submitAction(schemaId, payload);
      setTarget("");
      setPoisonTarget("");
      setSave(false);
    } finally {
      setSubmitting(false);
    }
  };

  const nightPayload = (): Record<string, unknown> => {
    if (role === "witch") {
      return { save, poison_target: poisonTarget || null };
    }
    return target ? { target } : {};
  };

  const nightNeedsTarget = role === "wolf" || role === "seer" || role === "guard";
  const canSubmitNight = !nightNeedsTarget || Boolean(target);
  const targetActionVisible =
    (legal.has("night_action") && nightNeedsTarget) ||
    legal.has("vote") ||
    legal.has("hunter_shoot");
  const selectableTargetIds = new Set(targetOptions.map((player) => player.id));
  const roleVisual = role ? roleVisuals[role] : null;
  const latestEvent = recentEvents[recentEvents.length - 1];

  return (
    <div className="overflow-hidden rounded-3xl border border-white/10 bg-[#100a18] shadow-[0_20px_60px_rgba(0,0,0,0.35)]">
      <header className="relative overflow-hidden border-b border-white/10 bg-[radial-gradient(circle_at_top_right,rgba(244,63,94,0.18),transparent_35%),linear-gradient(135deg,#1a0d20,#100b1a)] px-5 py-4 md:px-6">
        <div className="absolute -right-12 -top-20 h-48 w-48 rounded-full bg-rose-500/10 blur-3xl" />
        <div className="relative flex flex-wrap items-center justify-between gap-4">
          <div>
            <div className="text-[10px] font-bold uppercase tracking-[0.28em] text-rose-300/70">
              V6.1 Authoritative Werewolf
            </div>
            <div className="mt-1 flex items-baseline gap-3">
              <h2 className="text-2xl font-bold text-white">
                第 {state.round} 轮
              </h2>
              <span className="text-sm font-bold text-rose-200">
                {phaseLabels[state.phase]}
              </span>
            </div>
            <p className="mt-1 max-w-2xl text-xs leading-relaxed text-zinc-400">
              {phaseHints[state.phase]}
            </p>
          </div>
          <div className={`rounded-2xl border px-4 py-3 ${roleVisual?.tone ?? "border-white/10 bg-white/5 text-zinc-200"}`}>
            <div className="text-[10px] opacity-60">你的身份</div>
            <div className="mt-0.5 flex items-center gap-2 text-base font-bold">
              <span>{roleVisual?.icon ?? "?"}</span>
              <span>{role ? roleLabels[role] : "未知"}</span>
              <span className="text-xs font-normal opacity-65">
                {state.user.alive ? "存活" : "已出局"}
              </span>
            </div>
          </div>
        </div>
      </header>

      <div className="grid min-h-[390px] lg:grid-cols-[minmax(0,1fr)_320px]">
        <section className="border-b border-white/10 p-4 md:p-5 lg:border-b-0 lg:border-r">
          <div className="mb-3 flex items-center justify-between">
            <div>
              <h3 className="text-sm font-bold text-zinc-100">存活席位</h3>
              <p className="mt-0.5 text-[10px] text-zinc-500">
                {targetActionVisible ? "点击可选玩家来指定本轮目标" : "身份信息由参与者投影严格隔离"}
              </p>
            </div>
            <div className="rounded-full border border-white/10 bg-white/5 px-2.5 py-1 text-[10px] text-zinc-400">
              {living.length} / {state.players.length} 存活
            </div>
          </div>

          <div className="grid grid-cols-2 gap-3 xl:grid-cols-3">
            {state.players.map((player) => {
              const revealedRole = player.role ??
                (state.known_wolves.includes(player.id) ? "wolf" : null);
              const visual = revealedRole ? roleVisuals[revealedRole] : null;
              const selectable = targetActionVisible && selectableTargetIds.has(player.id);
              const selected = target === player.id;
              return (
                <button
                  key={player.id}
                  type="button"
                  disabled={!selectable}
                  onClick={() => setTarget(player.id)}
                  className={`relative min-h-24 overflow-hidden rounded-2xl border bg-gradient-to-br p-3 text-left transition ${
                    !player.alive
                      ? "border-zinc-800 from-black/40 to-black/20 text-zinc-600"
                      : selected
                        ? "border-rose-300/70 from-rose-500/25 to-orange-500/10 text-white shadow-[0_0_24px_rgba(244,63,94,0.25)]"
                        : selectable
                          ? "border-white/15 from-white/[0.07] to-white/[0.025] text-zinc-100 hover:border-rose-300/40 hover:bg-white/10"
                          : `border-white/10 bg-gradient-to-br ${visual?.card ?? "from-white/[0.05] to-white/[0.015]"} text-zinc-200`
                  } ${selectable ? "cursor-pointer" : "cursor-default"}`}
                >
                  <div className="flex items-start justify-between gap-2">
                    <div>
                      <div className={`font-bold ${player.alive ? "" : "line-through"}`}>
                        {playerLabels[player.id] ?? player.id}
                        {player.id === state.user.id ? "（你）" : ""}
                      </div>
                      <div className="mt-1 text-[10px] text-zinc-500">
                        {player.alive ? "仍在场" : "已出局"}
                      </div>
                    </div>
                    <span className="text-lg">{visual?.icon ?? (player.alive ? "◇" : "×")}</span>
                  </div>
                  <div className="absolute bottom-3 left-3 text-[10px] text-zinc-400">
                    {revealedRole ? roleLabels[revealedRole] : "身份隐藏"}
                  </div>
                  {selected && (
                    <span className="absolute bottom-3 right-3 rounded-full bg-rose-500 px-2 py-0.5 text-[9px] font-bold text-white">
                      当前目标
                    </span>
                  )}
                </button>
              );
            })}
          </div>

          <div className="mt-4 grid gap-2 sm:grid-cols-2">
            {Object.keys(state.inspections).length > 0 && (
              <div className="rounded-xl border border-blue-300/20 bg-blue-400/10 p-3 text-xs text-blue-100">
                <div className="font-bold">查验记录</div>
                <div className="mt-1 text-[11px] text-blue-100/75">
                  {Object.entries(state.inspections).map(([id, inspectedRole]) => (
                    <span key={id} className="mr-3">
                      {playerLabels[id] ?? id}：{inspectedRole === "wolf" ? "狼人" : "好人"}
                    </span>
                  ))}
                </div>
              </div>
            )}
            {state.last_deaths.length > 0 && (
              <div className="rounded-xl border border-zinc-300/10 bg-white/[0.035] p-3 text-xs text-zinc-200">
                <div className="font-bold">最近出局</div>
                <div className="mt-1 text-[11px] text-zinc-500">
                  {state.last_deaths.map((id) => playerLabels[id] ?? id).join("、")}
                </div>
              </div>
            )}
          </div>
        </section>

        <aside className="flex flex-col bg-black/15 p-4 md:p-5">
          <div>
            <div className="text-[10px] font-bold uppercase tracking-[0.2em] text-zinc-500">
              Current Action
            </div>
            <h3 className="mt-1 text-lg font-bold text-white">{phaseLabels[state.phase]}</h3>
          </div>

          <div className="mt-4 flex-1 space-y-3">
            {targetActionVisible && (
              <div className="rounded-xl border border-white/10 bg-white/[0.035] p-3">
                <div className="text-[10px] text-zinc-500">已选择目标</div>
                <div className="mt-1 text-sm font-bold text-zinc-100">
                  {target ? playerLabels[target] ?? target : "请从左侧席位选择"}
                </div>
              </div>
            )}

            {role === "witch" && state.witch && legal.has("night_action") && (
              <div className="space-y-3 rounded-xl border border-fuchsia-300/20 bg-fuchsia-400/5 p-3">
                <div className="text-xs text-fuchsia-100">
                  今夜袭击目标：
                  <span className="font-bold">
                    {state.night_victim ? playerLabels[state.night_victim] ?? state.night_victim : "无"}
                  </span>
                </div>
                <label className="flex items-center gap-2 text-xs text-zinc-200">
                  <input
                    type="checkbox"
                    checked={save}
                    disabled={!state.witch.save_available || !state.night_victim}
                    onChange={(event) => setSave(event.target.checked)}
                    className="h-4 w-4 accent-fuchsia-500"
                  />
                  使用解药
                  <span className="ml-auto text-[10px] text-zinc-500">
                    {state.witch.save_available ? "可用" : "已使用"}
                  </span>
                </label>
                <TargetSelect
                  value={poisonTarget}
                  onChange={setPoisonTarget}
                  players={targetOptions}
                  label="毒药目标"
                  optional
                  disabled={!state.witch.poison_available}
                />
              </div>
            )}

            {legal.size === 0 && state.phase !== "finished" && (
              <div className="rounded-xl border border-violet-300/15 bg-violet-400/5 p-4 text-xs leading-relaxed text-violet-100/80">
                对局尚未开始。点击顶部的“开始对局”进入第一夜。
              </div>
            )}

            {legal.has("night_action") && (
              <ActionButton
                disabled={submitting || !canSubmitNight}
                onClick={() => perform("night_action", nightPayload())}
                label={role === "hunter" || role === "villager" ? "确认今夜无主动行动" : "提交夜间行动"}
              />
            )}
            {legal.has("vote") && (
              <ActionButton
                disabled={submitting || !target}
                onClick={() => perform("vote", { target })}
                label="提交放逐投票"
              />
            )}
            {legal.has("hunter_shoot") && (
              <ActionButton
                disabled={submitting || !target}
                onClick={() => perform("hunter_shoot", { target })}
                label="确认猎人开枪"
              />
            )}
            {legal.has("advance") && (
              <ActionButton
                disabled={submitting}
                onClick={() => perform("advance", {})}
                label="观看其他角色推进回合"
              />
            )}

            {state.phase === "finished" && (
              <div className="rounded-2xl border border-amber-300/30 bg-amber-400/10 p-5 text-center">
                <div className="text-2xl">✦</div>
                <div className="mt-2 font-bold text-amber-100">
                  {state.winner === "good" ? "好人阵营获胜" : "狼人阵营获胜"}
                </div>
              </div>
            )}
          </div>

          <div className="mt-4 border-t border-white/10 pt-3 text-[10px] text-zinc-600">
            {latestEvent
              ? `最近事件 #${latestEvent.sequence} · ${latestEvent.schema_id}`
              : "等待首个权威事件"}
          </div>
        </aside>
      </div>
    </div>
  );
}

function TargetSelect({
  value,
  onChange,
  players,
  label,
  optional = false,
  disabled = false,
}: {
  value: string;
  onChange: (value: string) => void;
  players: WerewolfProjection["players"];
  label: string;
  optional?: boolean;
  disabled?: boolean;
}) {
  return (
    <label className="flex w-full flex-col gap-1.5 text-xs text-zinc-300">
      {label}
      <select
        value={value}
        disabled={disabled}
        onChange={(event) => onChange(event.target.value)}
        className="w-full rounded-lg border border-white/10 bg-zinc-950 px-3 py-2.5 text-zinc-100 outline-none focus:border-fuchsia-300/40 disabled:opacity-40"
      >
        <option value="">{optional ? "不使用" : "请选择"}</option>
        {players.map((player) => (
          <option key={player.id} value={player.id}>{player.id === "user" ? "旅行者（你）" : player.id}</option>
        ))}
      </select>
    </label>
  );
}

function ActionButton({
  disabled,
  onClick,
  label,
}: {
  disabled: boolean;
  onClick: () => void;
  label: string;
}) {
  return (
    <button
      type="button"
      disabled={disabled}
      onClick={onClick}
      className="w-full rounded-xl bg-gradient-to-r from-rose-600 to-orange-500 px-4 py-3 text-sm font-bold text-white shadow-lg shadow-rose-950/40 transition hover:from-rose-500 hover:to-orange-400 disabled:cursor-not-allowed disabled:opacity-40"
    >
      {label}
    </button>
  );
}

export default WerewolfActivityRenderer;
