import { useMemo, useState } from "react";
import type { RendererProps } from "./StardustActivityPanel";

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

function isProjection(value: unknown): value is WerewolfProjection {
  return typeof value === "object" && value !== null && Array.isArray((value as WerewolfProjection).players);
}

export function WerewolfActivityRenderer({
  schemas,
  projection,
  submitAction,
  recentEvents,
}: RendererProps) {
  const [target, setTarget] = useState("");
  const [save, setSave] = useState(false);
  const [poisonTarget, setPoisonTarget] = useState("");
  const [submitting, setSubmitting] = useState(false);

  const state = isProjection(projection) ? projection : null;
  const legal = useMemo(() => new Set(schemas.map((schema) => schema.id)), [schemas]);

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

  return (
    <div className="space-y-4 rounded-2xl border border-rose-400/20 bg-rose-950/20 p-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <div className="text-xs uppercase tracking-[0.22em] text-rose-300/70">V6.1 Authoritative Werewolf</div>
          <div className="mt-1 text-lg font-bold text-rose-100">
            第 {state.round} 轮 · {phaseLabels[state.phase]}
          </div>
        </div>
        <div className="rounded-xl border border-white/10 bg-black/20 px-3 py-2 text-sm text-zinc-200">
          身份：<span className="font-bold text-rose-200">{role ? roleLabels[role] : "未知"}</span>
          <span className="ml-3 text-zinc-400">{state.user.alive ? "存活" : "已出局"}</span>
        </div>
      </div>

      <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
        {state.players.map((player) => (
          <div
            key={player.id}
            className={`rounded-xl border px-3 py-2 text-xs ${
              player.alive
                ? "border-white/10 bg-white/5 text-zinc-200"
                : "border-zinc-800 bg-black/20 text-zinc-600 line-through"
            }`}
          >
            <div className="font-semibold">{player.id === state.user.id ? "旅行者（你）" : player.id}</div>
            <div className="mt-1 text-[10px] text-zinc-400">
              {player.role ? roleLabels[player.role] : state.known_wolves.includes(player.id) ? "狼人同伴" : "身份隐藏"}
            </div>
          </div>
        ))}
      </div>

      {Object.keys(state.inspections).length > 0 && (
        <div className="rounded-xl border border-blue-400/20 bg-blue-950/20 p-3 text-xs text-blue-100">
          查验记录：
          {Object.entries(state.inspections).map(([id, inspectedRole]) => (
            <span key={id} className="ml-2">{id} = {inspectedRole === "wolf" ? "狼人" : "好人"}</span>
          ))}
        </div>
      )}

      {role === "witch" && state.witch && (
        <div className="rounded-xl border border-fuchsia-400/20 bg-fuchsia-950/20 p-3 text-xs text-fuchsia-100">
          今夜袭击目标：{state.night_victim ?? "无"}；解药{state.witch.save_available ? "可用" : "已用"}，毒药{state.witch.poison_available ? "可用" : "已用"}。
        </div>
      )}

      {state.last_deaths.length > 0 && (
        <div className="text-xs text-zinc-300">最近出局：{state.last_deaths.join("、")}</div>
      )}

      {legal.has("night_action") && (
        <div className="space-y-3">
          {nightNeedsTarget && (
            <TargetSelect value={target} onChange={setTarget} players={targetOptions} label="选择夜间目标" />
          )}
          {role === "witch" && state.witch && (
            <div className="space-y-2">
              <label className="flex items-center gap-2 text-xs text-zinc-200">
                <input
                  type="checkbox"
                  checked={save}
                  disabled={!state.witch.save_available || !state.night_victim}
                  onChange={(event) => setSave(event.target.checked)}
                />
                使用解药救下今夜目标
              </label>
              <TargetSelect
                value={poisonTarget}
                onChange={setPoisonTarget}
                players={targetOptions}
                label="毒药目标（可不选）"
                optional
                disabled={!state.witch.poison_available}
              />
            </div>
          )}
          <ActionButton
            disabled={submitting || !canSubmitNight}
            onClick={() => perform("night_action", nightPayload())}
            label="提交夜间行动"
          />
        </div>
      )}

      {legal.has("vote") && (
        <div className="flex flex-wrap items-end gap-3">
          <TargetSelect value={target} onChange={setTarget} players={targetOptions} label="投票放逐" />
          <ActionButton disabled={submitting || !target} onClick={() => perform("vote", { target })} label="提交投票" />
        </div>
      )}

      {legal.has("hunter_shoot") && (
        <div className="flex flex-wrap items-end gap-3">
          <TargetSelect value={target} onChange={setTarget} players={targetOptions} label="猎人开枪目标" />
          <ActionButton disabled={submitting || !target} onClick={() => perform("hunter_shoot", { target })} label="确认开枪" />
        </div>
      )}

      {legal.has("advance") && (
        <ActionButton disabled={submitting} onClick={() => perform("advance", {})} label="推进脚本对局" />
      )}

      {state.phase === "finished" && (
        <div className="rounded-xl border border-amber-400/30 bg-amber-950/20 p-4 text-center font-bold text-amber-100">
          {state.winner === "good" ? "好人阵营获胜" : "狼人阵营获胜"}
        </div>
      )}

      {recentEvents.length > 0 && (
        <div className="border-t border-white/10 pt-3 text-[11px] text-zinc-400">
          最近可见事件：{recentEvents.slice(-4).map((event) => event.schema_id).join(" · ")}
        </div>
      )}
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
    <label className="flex min-w-52 flex-col gap-1 text-xs text-zinc-300">
      {label}
      <select
        value={value}
        disabled={disabled}
        onChange={(event) => onChange(event.target.value)}
        className="rounded-lg border border-white/10 bg-zinc-950 px-3 py-2 text-zinc-100 disabled:opacity-40"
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
      className="rounded-xl bg-gradient-to-r from-rose-600 to-orange-600 px-4 py-2 text-xs font-bold text-white transition hover:from-rose-500 hover:to-orange-500 disabled:cursor-not-allowed disabled:opacity-40"
    >
      {label}
    </button>
  );
}

export default WerewolfActivityRenderer;
