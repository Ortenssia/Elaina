import { useMemo, useState } from "react";
import type { RendererProps } from "./StardustActivityPanel";

type Phase = "thorn_gate" | "inner_sanctum" | "finished";
type ObjectiveStatus = "locked" | "active" | "completed" | "failed";

interface ThornRuinsProjection {
  module_id: string;
  phase: Phase;
  turn: number;
  attributes: { body: number; insight: number; arcana: number };
  skills: { investigation: number; survival: number; combat: number };
  resources: { hp: number; max_hp: number; san: number; max_san: number };
  inventory: Array<{ id: string; charges: number }>;
  objectives: Array<{ id: string; status: ObjectiveStatus }>;
  gate_clue_found: boolean;
  gate_open: boolean;
  encounter: { id: string; hp: number; max_hp: number; active: boolean };
  last_check: {
    action: string;
    approach: string;
    roll: number;
    total: number;
    threshold: number;
    success: boolean;
  } | null;
  outcome: string | null;
}

const phaseLabels: Record<Phase, string> = {
  thorn_gate: "荆棘门扉",
  inner_sanctum: "遗迹内殿",
  finished: "远征终局",
};

const objectiveLabels: Record<string, string> = {
  discover_gate_rune: "解析门扉符文",
  enter_inner_sanctum: "进入遗迹内殿",
  seal_thorn_guardian: "封印荆棘守卫",
};

const statusLabels: Record<ObjectiveStatus, string> = {
  locked: "未解锁",
  active: "进行中",
  completed: "已完成",
  failed: "失败",
};

const approachLabels: Record<string, string> = {
  investigation: "调查",
  arcana: "奥术",
  force: "强行突破",
  strike: "正面攻击",
  ward: "结界封印",
};

const outcomeCopy: Record<string, { title: string; detail: string; tone: string }> = {
  ruins_secured: {
    title: "遗迹已封印",
    detail: "荆棘守卫被成功封印，失控的魔力重新归于沉寂。",
    tone: "border-emerald-300/30 bg-emerald-400/10 text-emerald-100",
  },
  expedition_failed: {
    title: "远征失败",
    detail: "生命或理智已经耗尽。权威事件链记录了这次失败。",
    tone: "border-rose-300/30 bg-rose-400/10 text-rose-100",
  },
  expedition_abandoned: {
    title: "远征已撤回",
    detail: "你选择保全自身并离开遗迹。此结局已被正式记录。",
    tone: "border-amber-300/30 bg-amber-400/10 text-amber-100",
  },
};

function isProjection(value: unknown): value is ThornRuinsProjection {
  if (typeof value !== "object" || value === null) return false;
  const state = value as Partial<ThornRuinsProjection>;
  return (
    state.module_id === "thorn_ruins" &&
    typeof state.turn === "number" &&
    typeof state.resources === "object" &&
    Array.isArray(state.inventory) &&
    Array.isArray(state.objectives)
  );
}

function itemCharges(state: ThornRuinsProjection, id: string) {
  return state.inventory.find((item) => item.id === id)?.charges ?? 0;
}

function sceneCopy(state: ThornRuinsProjection) {
  if (state.phase === "finished") {
    return "远征已经结束。结果、资源与目标状态均已写入权威事件链。";
  }
  if (state.phase === "inner_sanctum") {
    return state.encounter.active
      ? "门后的内殿被荆棘根系封锁。守卫从石座中苏醒，正阻止你接近遗迹核心。"
      : "内殿暂时恢复平静，残留的魔力沿着破裂石壁缓慢消散。";
  }
  if (state.gate_clue_found) {
    return "符文的排列规律已经显现。你可以用奥术重构封印，也可以承受反噬强行破门。";
  }
  return "扭曲的荆棘包围着古老门扉，低语从石缝中渗出。先找出符文规律，贸然接触可能损伤理智。";
}

function eventText(kind: string, payload: Record<string, unknown>) {
  switch (kind) {
    case "check_resolved":
      return `${approachLabels[String(payload.approach)] ?? payload.approach ?? "行动"}检定：${payload.total ?? "?"} / ${payload.threshold ?? "?"}，${payload.success ? "成功" : "失败"}`;
    case "objective_changed":
      return "目标状态发生变化";
    case "resources_changed":
      return `资源变化：HP ${payload.hp ?? "-"}，SAN ${payload.san ?? "-"}`;
    case "scene_changed":
      return "门扉开启，远征进入遗迹内殿";
    case "encounter_changed":
      return `守卫仍在抵抗，剩余生命 ${payload.encounter_hp ?? "?"}`;
    case "encounter_resolved":
      return "荆棘守卫已经被封印";
    case "item_consumed":
      return `使用现场补剂，HP ${payload.hp ?? "?"}，SAN ${payload.san ?? "?"}`;
    case "module_finished":
      return outcomeCopy[String(payload.outcome)]?.title ?? "远征结束";
    default:
      return kind.replace(/_/g, " ");
  }
}

export function ThornRuinsActivityRenderer({
  schemas,
  projection,
  submitAction,
  recentEvents,
}: RendererProps) {
  const [submitting, setSubmitting] = useState(false);
  const state = isProjection(projection) ? projection : null;
  const legal = useMemo(() => new Set(schemas.map((schema) => schema.id)), [schemas]);

  if (!state) {
    return <div className="text-sm text-rose-300">无法读取荆棘遗迹参与者投影。</div>;
  }

  const tonicCharges = itemCharges(state, "field_tonic");
  const chalkCharges = itemCharges(state, "ward_chalk");
  const canRecover =
    legal.has("recover") &&
    tonicCharges > 0 &&
    (state.resources.hp < state.resources.max_hp || state.resources.san < state.resources.max_san);
  const outcome = state.outcome ? outcomeCopy[state.outcome] : null;
  const visibleEvents = recentEvents
    .flatMap((event) =>
      event.visible_cartridge_events.map((visible) => ({
        sequence: event.sequence,
        kind: visible.kind,
        payload: visible.payload as Record<string, unknown>,
      })),
    )
    .slice(-4)
    .reverse();

  const perform = async (schemaId: string, payload: Record<string, unknown>) => {
    setSubmitting(true);
    try {
      await submitAction(schemaId, payload);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="overflow-hidden rounded-3xl border border-amber-200/15 bg-[#0d0a0a] shadow-[0_24px_70px_rgba(0,0,0,0.42)]">
      <header className="relative overflow-hidden border-b border-amber-100/10 bg-[radial-gradient(circle_at_82%_15%,rgba(245,158,11,0.2),transparent_34%),linear-gradient(135deg,#26150d,#120d0d_60%,#0b090d)] px-5 py-4 md:px-6">
        <div className="relative flex flex-wrap items-start justify-between gap-4">
          <div>
            <div className="text-[10px] font-bold uppercase tracking-[0.3em] text-amber-300/65">
              V6.2 Authoritative TRPG
            </div>
            <div className="mt-1 flex flex-wrap items-baseline gap-x-3 gap-y-1">
              <h2 className="text-2xl font-bold text-white">荆棘遗迹</h2>
              <span className="text-sm font-bold text-amber-200">{phaseLabels[state.phase]}</span>
              <span className="text-[10px] text-zinc-500">第 {state.turn} 回合</span>
            </div>
            <p className="mt-2 max-w-2xl text-xs leading-5 text-zinc-400">{sceneCopy(state)}</p>
          </div>
          <div className="grid min-w-[260px] grid-cols-2 gap-2">
            <ResourceMeter label="生命 HP" value={state.resources.hp} max={state.resources.max_hp} tone="rose" />
            <ResourceMeter label="理智 SAN" value={state.resources.san} max={state.resources.max_san} tone="violet" />
          </div>
        </div>
      </header>

      <div className="grid min-h-[430px] xl:grid-cols-[minmax(0,1fr)_340px]">
        <main className="border-b border-white/10 p-4 md:p-5 xl:border-b-0 xl:border-r">
          <div className="grid gap-4 lg:grid-cols-[minmax(0,1.25fr)_minmax(230px,0.75fr)]">
            <section className="space-y-4">
              <div className="rounded-2xl border border-white/10 bg-[linear-gradient(145deg,rgba(255,255,255,0.055),rgba(255,255,255,0.015))] p-4">
                <div className="flex items-center justify-between gap-3">
                  <div>
                    <div className="text-[10px] font-bold uppercase tracking-[0.22em] text-zinc-500">Current Scene</div>
                    <h3 className="mt-1 text-base font-bold text-zinc-100">{phaseLabels[state.phase]}</h3>
                  </div>
                  {state.phase === "inner_sanctum" && (
                    <div className="min-w-36 text-right">
                      <div className="text-[10px] text-zinc-500">荆棘守卫</div>
                      <div className="mt-1 text-xs font-bold text-rose-200">
                        {state.encounter.hp} / {state.encounter.max_hp} HP
                      </div>
                      <div className="mt-1.5 h-1.5 overflow-hidden rounded-full bg-white/10">
                        <div
                          className="h-full rounded-full bg-gradient-to-r from-rose-700 to-orange-400 transition-all"
                          style={{ width: `${Math.max(0, state.encounter.hp / state.encounter.max_hp) * 100}%` }}
                        />
                      </div>
                    </div>
                  )}
                </div>
                <p className="mt-4 text-sm leading-7 text-zinc-300">{sceneCopy(state)}</p>
                <div className="mt-4 grid grid-cols-2 gap-2 text-[11px] sm:grid-cols-4">
                  <Fact label="门扉线索" value={state.gate_clue_found ? "已发现" : "未知"} active={state.gate_clue_found} />
                  <Fact label="封印门" value={state.gate_open ? "已开启" : "关闭"} active={state.gate_open} />
                  <Fact label="现场补剂" value={`${tonicCharges} 次`} active={tonicCharges > 0} />
                  <Fact label="结界粉笔" value={`${chalkCharges} 次`} active={chalkCharges > 0} />
                </div>
              </div>

              {state.last_check && (
                <div className={`rounded-2xl border p-4 ${state.last_check.success ? "border-emerald-300/20 bg-emerald-400/[0.07]" : "border-rose-300/20 bg-rose-400/[0.07]"}`}>
                  <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                      <div className="text-[10px] font-bold uppercase tracking-[0.2em] text-zinc-500">Last Check</div>
                      <div className="mt-1 text-sm font-bold text-zinc-100">
                        {approachLabels[state.last_check.approach] ?? state.last_check.approach}
                      </div>
                    </div>
                    <div className="flex items-baseline gap-2">
                      <span className="text-2xl font-bold text-white">{state.last_check.total}</span>
                      <span className="text-xs text-zinc-500">/ 难度 {state.last_check.threshold}</span>
                      <span className={`rounded-full px-2 py-1 text-[10px] font-bold ${state.last_check.success ? "bg-emerald-400/15 text-emerald-200" : "bg-rose-400/15 text-rose-200"}`}>
                        {state.last_check.success ? "成功" : "失败"}
                      </span>
                    </div>
                  </div>
                  <div className="mt-2 text-[10px] text-zinc-500">
                    d20 投掷 {state.last_check.roll}，属性与技能修正后得到 {state.last_check.total}
                  </div>
                </div>
              )}

              <div className="rounded-2xl border border-white/10 bg-white/[0.025] p-4">
                <div className="text-[10px] font-bold uppercase tracking-[0.22em] text-zinc-500">Authoritative Events</div>
                <div className="mt-3 space-y-2">
                  {visibleEvents.length === 0 ? (
                    <div className="text-xs text-zinc-600">等待首个远征事件。</div>
                  ) : (
                    visibleEvents.map((event, index) => (
                      <div key={`${event.sequence}-${event.kind}-${index}`} className="flex gap-3 rounded-xl border border-white/[0.06] bg-black/20 px-3 py-2.5">
                        <span className="text-[10px] font-bold text-amber-300/50">#{event.sequence}</span>
                        <span className="text-xs text-zinc-300">{eventText(event.kind, event.payload)}</span>
                      </div>
                    ))
                  )}
                </div>
              </div>
            </section>

            <aside className="space-y-4">
              <div className="rounded-2xl border border-white/10 bg-white/[0.025] p-4">
                <div className="text-[10px] font-bold uppercase tracking-[0.22em] text-zinc-500">Objectives</div>
                <div className="mt-3 space-y-2">
                  {state.objectives.map((objective) => (
                    <div key={objective.id} className="flex items-center gap-2 rounded-xl border border-white/[0.06] bg-black/20 px-3 py-2.5">
                      <span className={`h-2 w-2 rounded-full ${objective.status === "completed" ? "bg-emerald-400" : objective.status === "active" ? "bg-amber-400" : objective.status === "failed" ? "bg-rose-400" : "bg-zinc-700"}`} />
                      <div className="min-w-0 flex-1">
                        <div className="truncate text-xs font-bold text-zinc-200">{objectiveLabels[objective.id] ?? objective.id}</div>
                        <div className="mt-0.5 text-[9px] text-zinc-600">{statusLabels[objective.status]}</div>
                      </div>
                    </div>
                  ))}
                </div>
              </div>

              <div className="rounded-2xl border border-white/10 bg-white/[0.025] p-4">
                <div className="text-[10px] font-bold uppercase tracking-[0.22em] text-zinc-500">Explorer Sheet</div>
                <div className="mt-3 grid grid-cols-3 gap-2">
                  <Stat label="体魄" value={state.attributes.body} />
                  <Stat label="洞察" value={state.attributes.insight} />
                  <Stat label="奥术" value={state.attributes.arcana} />
                  <Stat label="调查" value={state.skills.investigation} />
                  <Stat label="生存" value={state.skills.survival} />
                  <Stat label="战斗" value={state.skills.combat} />
                </div>
              </div>
            </aside>
          </div>
        </main>

        <aside className="flex flex-col bg-black/20 p-4 md:p-5">
          <div>
            <div className="text-[10px] font-bold uppercase tracking-[0.22em] text-zinc-500">Legal Actions</div>
            <h3 className="mt-1 text-lg font-bold text-white">选择本回合行动</h3>
            <p className="mt-1 text-[10px] leading-5 text-zinc-500">
              仅显示当前权威 action window 开放的操作，结果由规则运行时结算。
            </p>
          </div>

          <div className="mt-4 flex-1 space-y-2.5">
            {legal.size === 0 && state.phase !== "finished" && (
              <div className="rounded-xl border border-amber-300/15 bg-amber-400/5 p-4 text-xs leading-6 text-amber-100/80">
                远征尚未开始。点击顶部的“开始对局”打开第一个行动窗口。
              </div>
            )}

            {legal.has("investigate") && !state.gate_clue_found && (
              <ActionButton
                disabled={submitting}
                onClick={() => perform("investigate", {})}
                title="调查荆棘门扉"
                detail="洞察 + 调查，对抗难度 14；失败损失 2 SAN。"
              />
            )}
            {legal.has("breach_gate") && (
              <>
                <ActionButton
                  disabled={submitting || !state.gate_clue_found}
                  onClick={() => perform("breach_gate", { approach: "arcana" })}
                  title="以奥术开启门扉"
                  detail="奥术 + 调查，对抗难度 14。"
                />
                <ActionButton
                  disabled={submitting || !state.gate_clue_found}
                  onClick={() => perform("breach_gate", { approach: "force" })}
                  title="强行突破门扉"
                  detail="体魄 + 生存，对抗难度 14。"
                />
              </>
            )}
            {legal.has("confront_guardian") && (
              <>
                <ActionButton
                  disabled={submitting}
                  onClick={() => perform("confront_guardian", { approach: "strike" })}
                  title="正面攻击守卫"
                  detail="体魄 + 战斗，对抗难度 14。"
                />
                <ActionButton
                  disabled={submitting || chalkCharges === 0}
                  onClick={() => perform("confront_guardian", { approach: "ward" })}
                  title="使用结界粉笔"
                  detail={chalkCharges > 0 ? "消耗粉笔并获得 +4 修正。" : "结界粉笔已耗尽。"}
                />
              </>
            )}
            {legal.has("recover") && (
              <ActionButton
                disabled={submitting || !canRecover}
                onClick={() => perform("recover", { item_id: "field_tonic" })}
                title="使用现场补剂"
                detail={tonicCharges > 0 ? "恢复 4 HP 与 2 SAN，无法超过上限。" : "现场补剂已耗尽。"}
              />
            )}
            {legal.has("retreat") && (
              <ActionButton
                disabled={submitting}
                onClick={() => perform("retreat", {})}
                title="撤离荆棘遗迹"
                detail="立即结束远征并记录撤离结局。"
                danger
              />
            )}

            {state.phase === "finished" && (
              <div className={`rounded-2xl border p-5 ${outcome?.tone ?? "border-white/10 bg-white/5 text-zinc-100"}`}>
                <div className="text-[10px] font-bold uppercase tracking-[0.22em] opacity-60">Terminal Result</div>
                <div className="mt-2 text-lg font-bold">{outcome?.title ?? state.outcome ?? "远征结束"}</div>
                <p className="mt-2 text-xs leading-6 opacity-75">{outcome?.detail ?? "权威远征已经结束。"}</p>
              </div>
            )}
          </div>

          <div className="mt-4 border-t border-white/10 pt-3 text-[10px] text-zinc-600">
            HP、SAN、物品、目标与结局仅来自参与者投影。
          </div>
        </aside>
      </div>
    </div>
  );
}

function ResourceMeter({
  label,
  value,
  max,
  tone,
}: {
  label: string;
  value: number;
  max: number;
  tone: "rose" | "violet";
}) {
  const width = `${Math.max(0, value / max) * 100}%`;
  return (
    <div className="rounded-2xl border border-white/10 bg-black/25 px-3 py-2.5">
      <div className="flex items-center justify-between gap-2 text-[10px] text-zinc-500">
        <span>{label}</span>
        <span className="font-bold text-zinc-200">{value} / {max}</span>
      </div>
      <div className="mt-2 h-1.5 overflow-hidden rounded-full bg-white/10">
        <div
          className={`h-full rounded-full transition-all ${tone === "rose" ? "bg-gradient-to-r from-rose-700 to-orange-400" : "bg-gradient-to-r from-violet-700 to-fuchsia-400"}`}
          style={{ width }}
        />
      </div>
    </div>
  );
}

function Fact({ label, value, active }: { label: string; value: string; active: boolean }) {
  return (
    <div className="rounded-xl border border-white/[0.07] bg-black/20 px-3 py-2">
      <div className="text-[9px] text-zinc-600">{label}</div>
      <div className={`mt-0.5 font-bold ${active ? "text-amber-200" : "text-zinc-400"}`}>{value}</div>
    </div>
  );
}

function Stat({ label, value }: { label: string; value: number }) {
  return (
    <div className="rounded-xl border border-white/[0.07] bg-black/20 p-2.5 text-center">
      <div className="text-[9px] text-zinc-600">{label}</div>
      <div className="mt-1 text-base font-bold text-zinc-200">{value}</div>
    </div>
  );
}

function ActionButton({
  disabled,
  onClick,
  title,
  detail,
  danger = false,
}: {
  disabled: boolean;
  onClick: () => void;
  title: string;
  detail: string;
  danger?: boolean;
}) {
  return (
    <button
      type="button"
      disabled={disabled}
      onClick={onClick}
      className={`w-full rounded-xl border px-3 py-3 text-left transition disabled:cursor-not-allowed disabled:opacity-35 ${
        danger
          ? "border-rose-300/15 bg-rose-400/[0.06] hover:border-rose-300/35 hover:bg-rose-400/10"
          : "border-amber-300/15 bg-amber-400/[0.06] hover:border-amber-300/35 hover:bg-amber-400/10"
      }`}
    >
      <div className={`text-xs font-bold ${danger ? "text-rose-100" : "text-amber-100"}`}>{title}</div>
      <div className="mt-1 text-[10px] leading-4 text-zinc-500">{detail}</div>
    </button>
  );
}

export default ThornRuinsActivityRenderer;
