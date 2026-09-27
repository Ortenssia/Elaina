// Generic Stardust Activity Panel
//
// This component provides a generic fallback UI for any Activity cartridge
// that does not have a specialized renderer. It consumes only participant
// projections and submits typed intents — it never reads authoritative
// state or hidden information.
//
// Features:
// - Lifecycle controls (start, pause, resume, finish)
// - Participant list with controller indicators
// - Action window display and intent submission
// - Event projection log with visibility filtering
// - GOD input with delimiter shortcut
// - Effect status panel
// - Checkpoint and branch controls
// - Observer support

import { useState, useEffect, useCallback, useRef, type ComponentType } from "react";
import activityProtocol, {
  type ActivityInstanceView,
  type ActionIntentPayload,
  type EventProjection,
  type ActionSchemaView,
  type GodPreview,
  type EffectView,
  type ActivityTurnStatus,
  type ActivityControllerStatus,
  type ActivityLifecycleState,
} from "../Service/activityProtocol";

// ── Props ────────────────────────────────────────────────────────

interface StardustActivityPanelProps {
  instanceId: string;
  participantId: string;
  /**
   * If true, this participant is a read-only observer.
   * Observers can see projections but cannot submit actions.
   */
  isObserver?: boolean;
  /**
   * Optional renderer override for cartridge-specific UI.
   * Receives the current schemas and a submitAction callback.
   */
  renderer?: ComponentType<RendererProps>;
}

export interface RendererProps {
  schemas: ActionSchemaView[];
  projection: unknown;
  submitAction: (schemaId: string, payload: Record<string, unknown>) => Promise<void>;
  recentEvents: EventProjection[];
  turnStatus: ActivityTurnStatus | null;
  controllerStatus: ActivityControllerStatus | null;
  lifecycleState: ActivityLifecycleState;
}

// ── Component ────────────────────────────────────────────────────

function StardustActivityPanel({
  instanceId,
  participantId,
  isObserver = false,
  renderer,
}: StardustActivityPanelProps) {
  const Renderer = renderer;
  const [view, setView] = useState<ActivityInstanceView | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [godInput, setGodInput] = useState("");
  const [godPreview, setGodPreview] = useState<GodPreview | null>(null);
  const [effects, setEffects] = useState<EffectView[]>([]);
  const [actionPayload, setActionPayload] = useState("{}");
  const [controllerRunning, setControllerRunning] = useState(false);
  const controllerRunRef = useRef(false);

  // ── Poll view ─────────────────────────────────────────────────

  const refreshView = useCallback(async () => {
    try {
      const v = await activityProtocol.getActivityView(instanceId, participantId);
      setView(v);
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [instanceId, participantId]);

  const runControllers = useCallback(async (resume = false) => {
    if (controllerRunRef.current) return;
    controllerRunRef.current = true;
    setControllerRunning(true);
    try {
      const result = await activityProtocol.runControllers(instanceId, resume);
      if (result.status === "paused") {
        const reason = result.fault?.reason ?? "大模型角色未能提交合法行动";
        setError(`角色控制器已暂停对局：${reason}`);
      } else {
        setError(null);
      }
      await refreshView();
    } catch (e) {
      setError(`角色控制器执行失败：${String(e)}`);
    } finally {
      controllerRunRef.current = false;
      setControllerRunning(false);
    }
  }, [instanceId, refreshView]);

  useEffect(() => {
    refreshView();
    const interval = setInterval(refreshView, 5000);
    return () => clearInterval(interval);
  }, [refreshView]);

  useEffect(() => {
    const pending = view?.controller_status?.pending_participants.length ?? 0;
    if (view?.lifecycle_state === "running" && pending > 0 && !controllerRunning) {
      void runControllers(false);
    }
  }, [controllerRunning, runControllers, view]);

  // Refresh effects periodically
  useEffect(() => {
    const fetchEffects = async () => {
      try {
        const eff = await activityProtocol.getPendingEffects(instanceId);
        setEffects(eff);
      } catch { /* ignore */ }
    };
    fetchEffects();
    const interval = setInterval(fetchEffects, 10000);
    return () => clearInterval(interval);
  }, [instanceId]);

  // ── Lifecycle actions ──────────────────────────────────────────

  const startActivity = async () => {
    try {
      await activityProtocol.transitionLifecycle(instanceId, "running");
      await runControllers(false);
    } catch (e) {
      setError(String(e));
    }
  };

  const pauseActivity = async () => {
    try {
      await activityProtocol.transitionLifecycle(instanceId, "paused");
      await refreshView();
    } catch (e) {
      setError(String(e));
    }
  };

  const resumeActivity = async () => {
    try {
      if (view?.controller_status?.fault) {
        await runControllers(true);
      } else {
        await activityProtocol.transitionLifecycle(instanceId, "running");
        await runControllers(false);
      }
    } catch (e) {
      setError(String(e));
    }
  };

  // ── Action submission ──────────────────────────────────────────

  const submitAction = async (schemaId: string) => {
    if (!view) return;
    if (controllerRunning || (view.controller_status?.pending_participants.length ?? 0) > 0) {
      setError("请等待其他角色完成独立行动。");
      return;
    }
    try {
      let payload: Record<string, unknown> = {};
      try {
        payload = JSON.parse(actionPayload);
      } catch {
        // Use empty payload on parse error
      }
      const intent: ActionIntentPayload = {
        action_id: `action_${crypto.randomUUID()}`,
        schema_id: schemaId,
        actor: participantId,
        payload,
        expected_state_hash: view.state_content_hash,
      };
      const result = await activityProtocol.submitAction(instanceId, intent);
      if ("rejected" in result) {
        setError(`Action rejected: ${result.rejected}`);
      } else {
        setActionPayload("{}");
        await runControllers(false);
      }
    } catch (e) {
      setError(String(e));
    }
  };

  // ── GOD input ──────────────────────────────────────────────────

  const handleGodInput = async () => {
    try {
      const preview = await activityProtocol.godPreview(instanceId, godInput);
      if (preview) {
        setGodPreview(preview);
      }
    } catch (e) {
      setError(String(e));
    }
  };

  const confirmGodBatch = async () => {
    try {
      const result = await activityProtocol.godExecute(instanceId);
      if (result.kind === "rejected") {
        setError(`GOD rejected: ${result.reasons.join("; ")}`);
      } else if (result.kind === "executed") {
        setGodInput("");
        setGodPreview(null);
        await refreshView();
      }
    } catch (e) {
      setError(String(e));
    }
  };

  const cancelGodBatch = () => {
    setGodPreview(null);
  };

  // ── Checkpoint ─────────────────────────────────────────────────

  const createCheckpoint = async () => {
    try {
      await activityProtocol.createCheckpoint(instanceId);
      await refreshView();
    } catch (e) {
      setError(String(e));
    }
  };

  // ── Effects ────────────────────────────────────────────────────

  const handleRetryEffect = async (effectId: string) => {
    try {
      await activityProtocol.retryEffect(effectId);
    } catch (e) {
      setError(String(e));
    }
  };

  const handleCancelEffect = async (effectId: string) => {
    try {
      await activityProtocol.cancelEffect(effectId);
    } catch (e) {
      setError(String(e));
    }
  };

  const insertGodDelimiter = () => {
    setGodInput("\u{27E6}\u{27E7}");
  };

  const submitRendererAction = async (
    schemaId: string,
    payload: Record<string, unknown>,
  ) => {
    if (!view) return;
    if (controllerRunning || (view.controller_status?.pending_participants.length ?? 0) > 0) {
      const message = "请等待其他角色完成独立行动。";
      setError(message);
      throw new Error(message);
    }
    try {
      const intent: ActionIntentPayload = {
        action_id: `action_${crypto.randomUUID()}`,
        schema_id: schemaId,
        actor: participantId,
        payload,
        expected_state_hash: view.state_content_hash,
      };
      const result = await activityProtocol.submitAction(instanceId, intent);
      if ("rejected" in result) {
        setError(`行动被拒绝：${result.rejected}`);
      } else {
        await runControllers(false);
      }
    } catch (e) {
      setError(`行动提交失败：${String(e)}`);
      throw e;
    }
  };

  // ── Render helpers ─────────────────────────────────────────────

  const lifecycleLabel = (state: string): string => {
    switch (state) {
      case "draft": return "草稿";
      case "lobby": return "房间";
      case "running": return "进行中";
      case "paused": return "已暂停";
      case "finished": return "已结束";
      case "faulted": return "故障";
      case "abandoned": return "已放弃";
      default: return state;
    }
  };

  const lifecycleColor = (state: string): string => {
    switch (state) {
      case "running": return "#4CAF50";
      case "paused": return "#FF9800";
      case "finished": return "#2196F3";
      case "faulted": return "#F44336";
      case "abandoned": return "#9E9E9E";
      default: return "#757575";
    }
  };

  const pendingControllers = view?.controller_status?.pending_participants ?? [];
  const controllersPending = controllerRunning
    || (view?.lifecycle_state === "running" && pendingControllers.length > 0);

  // ── Loading ────────────────────────────────────────────────────

  if (loading) {
    return (
      <div className="flex h-full items-center justify-center rounded-3xl border border-white/10 bg-[#100a18] text-sm tracking-[0.2em] text-violet-200">
        <span className="animate-pulse">正在读取权威对局...</span>
      </div>
    );
  }

  if (!view) {
    return (
      <div className="flex h-full flex-col items-center justify-center rounded-3xl border border-rose-400/20 bg-rose-950/30 p-8 text-rose-100">
        <p className="text-lg font-bold">无法打开对局</p>
        <p className="mt-2 text-xs text-rose-200/70">{instanceId}</p>
        <p className="mt-4 max-w-xl text-sm">{error}</p>
      </div>
    );
  }

  return (
    <div className="flex h-full min-h-0 flex-col overflow-hidden rounded-3xl border border-violet-300/15 bg-gradient-to-br from-[#100a18] to-[#180f2b] shadow-[0_24px_80px_rgba(0,0,0,0.5)]">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-violet-500/20 bg-black/40 px-5 py-3 backdrop-blur-md">
        <div className="min-w-0">
          <div className="flex items-center gap-3">
            <span className="truncate text-base font-bold text-transparent bg-clip-text bg-gradient-to-r from-violet-200 to-fuchsia-200">
              {view.cartridge_id}
            </span>
            <span
              className="rounded-full px-2.5 py-0.5 text-[10px] font-bold text-white shadow-sm"
              style={{ backgroundColor: lifecycleColor(view.lifecycle_state) }}
            >
              {lifecycleLabel(view.lifecycle_state)}
            </span>
            {view.is_god_modified && (
              <span className="rounded-full border border-amber-300/30 bg-amber-300/10 px-2 py-0.5 text-[10px] font-medium text-amber-200 shadow-[0_0_8px_rgba(251,191,36,0.2)]">
                GOD 已修改
              </span>
            )}
          </div>
          <div className="mt-1 flex items-center gap-2 truncate text-[10px] text-violet-300/60">
            <span>{view.participants.length} 名参与者</span>
            <span>•</span>
            <span>实例: {instanceId.split("-")[0]}...</span>
          </div>
        </div>

        <div className="flex items-center gap-2">
          {view.lifecycle_state === "draft" && (
            <button
              onClick={() => activityProtocol.transitionLifecycle(instanceId, "lobby").then(refreshView)}
              className="rounded-lg border border-violet-400/30 bg-violet-500/20 px-3 py-1.5 text-xs font-bold text-violet-100 transition-colors hover:bg-violet-500/40"
            >
              打开房间
            </button>
          )}
          {view.lifecycle_state === "lobby" && (
            <button
              onClick={startActivity}
              className="rounded-lg bg-gradient-to-r from-rose-600 to-orange-500 px-4 py-1.5 text-xs font-bold text-white shadow-[0_0_15px_rgba(244,63,94,0.4)] transition-all hover:scale-105 hover:from-rose-500 hover:to-orange-400"
            >
              开始对局
            </button>
          )}
          {view.lifecycle_state === "running" && (
            <button
              onClick={pauseActivity}
              className="rounded-lg border border-amber-400/30 bg-amber-500/20 px-3 py-1.5 text-xs font-bold text-amber-100 transition-colors hover:bg-amber-500/40"
            >
              暂停
            </button>
          )}
          {view.lifecycle_state === "paused" && (
            <button
              onClick={resumeActivity}
              className="rounded-lg border border-emerald-400/30 bg-emerald-500/20 px-3 py-1.5 text-xs font-bold text-emerald-100 transition-colors hover:bg-emerald-500/40"
            >
              {view.controller_status?.fault ? "重试角色行动" : "继续"}
            </button>
          )}
          <button
            onClick={createCheckpoint}
            className="rounded-lg border border-white/10 bg-white/5 px-3 py-1.5 text-xs font-medium text-zinc-300 transition-colors hover:bg-white/10"
          >
            保存检查点
          </button>
        </div>
      </div>

      {error && (
        <div className="flex items-center justify-between border-b border-rose-500/30 bg-rose-950/40 px-5 py-2 text-xs text-rose-200 backdrop-blur-sm">
          <span>{error}</span>
          <button onClick={() => setError(null)} className="px-2 text-rose-300 hover:text-white transition-colors">
            关闭
          </button>
        </div>
      )}

      {(controllersPending || view.controller_status?.fault) && (
        <div className="flex items-center justify-between gap-4 border-b border-violet-400/20 bg-violet-950/50 px-5 py-2.5 text-xs text-violet-100">
          <div className="min-w-0">
            <div className="font-bold">
              {view.controller_status?.fault ? "角色控制器已暂停" : "其他角色正在独立思考"}
            </div>
            <div className="mt-0.5 truncate text-violet-200/65">
              {view.controller_status?.fault
                ? `${view.controller_status.fault.participant_id} · ${view.controller_status.fault.stage ?? "unknown"}: ${view.controller_status.fault.reason}`
                : pendingControllers.join("、")}
            </div>
          </div>
          {view.controller_status?.fault && (
            <button
              onClick={resumeActivity}
              disabled={controllerRunning}
              className="shrink-0 rounded-lg bg-violet-500 px-3 py-1.5 font-bold text-white disabled:opacity-50"
            >
              {controllerRunning ? "重试中..." : "重试"}
            </button>
          )}
        </div>
      )}

      <main className="min-h-0 flex-1 overflow-y-auto p-4 md:p-6 [&::-webkit-scrollbar]:w-1.5 [&::-webkit-scrollbar-track]:bg-transparent [&::-webkit-scrollbar-thumb]:bg-violet-500/30 hover:[&::-webkit-scrollbar-thumb]:bg-violet-400/50 [&::-webkit-scrollbar-thumb]:rounded-full">
        {/* Render Primary View: either Custom Renderer or Generic Action Form */}
        {Renderer ? (
          <Renderer
            schemas={controllersPending ? [] : view.legal_schemas}
            projection={view.cartridge_projection}
            submitAction={submitRendererAction}
            recentEvents={view.recent_events}
            turnStatus={view.turn_status ?? null}
            controllerStatus={view.controller_status ?? null}
            lifecycleState={view.lifecycle_state}
          />
        ) : (
          <div className="mb-6 flex flex-col gap-4 rounded-2xl border border-violet-400/20 bg-black/20 p-5 shadow-lg backdrop-blur-sm">
            {isObserver ? (
              <div className="flex items-center justify-center rounded-xl border border-cyan-500/20 bg-cyan-900/20 p-6 text-sm text-cyan-200">
                <span className="font-medium tracking-wide">以只读观察者身份连接，已禁用行动提交。</span>
              </div>
            ) : (
              view.active_window && view.lifecycle_state === "running" && !controllersPending ? (
                <div className="flex flex-col gap-4">
                  <div className="flex items-center justify-between border-b border-violet-500/20 pb-3">
                    <h3 className="text-sm font-bold text-violet-200">
                      行动窗口: <span className="text-violet-100">{view.active_window.mode}</span>
                    </h3>
                    {view.active_window.participants.length > 0 && (
                      <span className="text-xs text-violet-300/70">
                        等待: {view.active_window.participants.join(", ")}
                      </span>
                    )}
                  </div>
                  <div className="flex flex-col gap-3">
                    <div className="flex flex-col gap-1.5">
                      <label className="text-[10px] font-bold uppercase tracking-wider text-violet-300/60">选择行动</label>
                      <select
                        className="rounded-xl border border-violet-500/30 bg-black/40 px-4 py-2.5 text-sm text-violet-100 outline-none transition-all focus:border-violet-400/60 focus:bg-black/60 focus:ring-1 focus:ring-violet-500/50"
                        onChange={(e) => {
                          const schema = view.legal_schemas.find((s) => s.id === e.target.value);
                          if (schema) {
                            setActionPayload(JSON.stringify(schema.payload_schema, null, 2));
                          }
                        }}
                        defaultValue=""
                      >
                        <option value="" disabled className="bg-[#151020]">请选择您的行动...</option>
                        {view.legal_schemas.map((s) => (
                          <option key={s.id} value={s.id} className="bg-[#151020]">{s.description || s.id}</option>
                        ))}
                      </select>
                    </div>

                    <div className="flex flex-col gap-1.5">
                      <label className="text-[10px] font-bold uppercase tracking-wider text-violet-300/60">负载数据 (JSON)</label>
                      <textarea
                        className="min-h-[120px] resize-y rounded-xl border border-violet-500/30 bg-black/40 px-4 py-3 font-mono text-xs text-violet-200 outline-none transition-all focus:border-violet-400/60 focus:bg-black/60 focus:ring-1 focus:ring-violet-500/50"
                        value={actionPayload}
                        onChange={(e) => setActionPayload(e.target.value)}
                        placeholder='{"key": "value"}'
                      />
                    </div>

                    <div className="mt-2 flex flex-wrap gap-2">
                      {view.legal_schemas.map((schema) => (
                        <button
                          key={schema.id}
                          onClick={() => submitAction(schema.id)}
                          title={schema.description}
                          className="rounded-lg bg-gradient-to-r from-violet-600 to-indigo-600 px-4 py-2 text-xs font-bold text-white shadow-[0_4px_14px_rgba(124,58,237,0.3)] transition-all hover:-translate-y-0.5 hover:shadow-[0_6px_20px_rgba(124,58,237,0.4)] active:translate-y-0"
                        >
                          提交 {schema.id}
                        </button>
                      ))}
                    </div>
                  </div>
                </div>
              ) : (
                <div className="flex items-center justify-center py-6 text-sm text-violet-300/50">
                  {view.lifecycle_state === "running" ? "当前不在您的行动窗口内。" : "对局尚未开始。"}
                </div>
              )
            )}
          </div>
        )}

        {/* Advanced Tools Accordion */}
        <details className="mt-6 overflow-hidden rounded-2xl border border-violet-500/20 bg-black/20 backdrop-blur-sm transition-all open:bg-black/40 open:shadow-[0_8px_32px_rgba(0,0,0,0.4)] group">
          <summary className="cursor-pointer list-none select-none px-5 py-4 text-sm font-bold text-violet-200 transition-colors hover:bg-white/[0.03]">
            高级工具与对局记录
            <span className="ml-2 font-normal text-violet-300/50 text-xs">
              参与者、事件日志、GOD 权限、待处理效果
            </span>
          </summary>
          <div className="grid gap-4 border-t border-violet-500/20 p-5 lg:grid-cols-2">
            {/* Participants */}
            <section className="rounded-xl border border-white/5 bg-white/[0.02] p-4 transition-colors hover:bg-white/[0.03]">
              <h3 className="flex items-center gap-2 text-xs font-bold text-violet-200">
                <div className="h-1.5 w-1.5 rounded-full bg-violet-400"></div>
                参与者 ({view.participants.length})
                {view.observers.length > 0 && <span className="font-normal text-violet-400/60">+ {view.observers.length} 观察者</span>}
              </h3>
              <div className="mt-3 grid grid-cols-2 gap-2 text-[11px]">
                {view.participants.map((participant) => (
                  <div
                    key={participant.id}
                    className={`rounded-lg border px-3 py-2 transition-all ${
                      participant.id === participantId
                        ? "border-violet-400/40 bg-violet-500/10 text-violet-100 shadow-[inset_0_0_12px_rgba(139,92,246,0.1)]"
                        : "border-white/5 bg-black/20 text-zinc-300"
                    }`}
                  >
                    <div className="flex items-center justify-between">
                      <span className="font-bold truncate">{participant.display_name}</span>
                      {participant.id === participantId && <span className="text-[9px] text-violet-300">YOU</span>}
                    </div>
                    <div className="mt-1 text-[10px] text-violet-300/60">
                      {participant.controller_kind}
                      {participant.team ? ` · 团队: ${participant.team}` : ""}
                    </div>
                  </div>
                ))}
              </div>
            </section>

            {/* Recent Events */}
            <section className="rounded-xl border border-white/5 bg-white/[0.02] p-4 transition-colors hover:bg-white/[0.03]">
              <h3 className="flex items-center gap-2 text-xs font-bold text-violet-200">
                <div className="h-1.5 w-1.5 rounded-full bg-cyan-400"></div>
                最近事件
              </h3>
              <div className="mt-3 max-h-[140px] space-y-1.5 overflow-y-auto pr-2 [&::-webkit-scrollbar]:w-1.5 [&::-webkit-scrollbar-track]:bg-transparent [&::-webkit-scrollbar-thumb]:bg-cyan-500/30 hover:[&::-webkit-scrollbar-thumb]:bg-cyan-400/50 [&::-webkit-scrollbar-thumb]:rounded-full">
                {view.recent_events.length === 0 ? (
                  <p className="py-2 text-[11px] text-violet-300/40">暂无历史事件记录。</p>
                ) : (
                  view.recent_events.slice(-10).reverse().map((event) => (
                    <div
                      key={event.event_id}
                      className="flex items-center gap-2.5 rounded-md px-2 py-1.5 text-[10px] hover:bg-white/5 transition-colors"
                    >
                      <span className="font-mono text-cyan-500/60 w-6">#{event.sequence}</span>
                      <span className="font-medium text-violet-200 flex-1 truncate">{event.schema_id}</span>
                      <span className="text-violet-300/50 truncate max-w-[80px]">{event.actor.substring(0,8)}</span>
                      {event.has_terminal_result && <span className="text-rose-400" title="Terminal Event">■</span>}
                    </div>
                  ))
                )}
              </div>
            </section>

            {/* GOD Authority */}
            {!isObserver && (
              <section className="rounded-xl border border-amber-500/20 bg-amber-950/10 p-4 shadow-[inset_0_0_20px_rgba(251,191,36,0.02)] lg:col-span-2">
                <h3 className="flex items-center gap-2 text-xs font-bold text-amber-200">
                  <div className="h-1.5 w-1.5 rounded-full bg-amber-400 shadow-[0_0_8px_rgba(251,191,36,0.8)] animate-pulse"></div>
                  GOD Authority
                </h3>
                <div className="mt-3 flex flex-wrap gap-2">
                  <textarea
                    value={godInput}
                    onChange={(event) => setGodInput(event.target.value)}
                    placeholder="在此输入 GOD 指令... ⟦god command⟧"
                    rows={2}
                    className="min-w-0 flex-1 resize-y rounded-xl border border-amber-500/30 bg-black/40 px-3 py-2.5 text-xs text-amber-50 placeholder-amber-200/30 outline-none transition-all focus:border-amber-400/60 focus:bg-black/60 focus:ring-1 focus:ring-amber-500/50"
                  />
                  <div className="flex flex-col gap-2 justify-center">
                    <button
                      onClick={insertGodDelimiter}
                      className="rounded-lg border border-amber-500/20 bg-amber-500/10 px-3 py-1.5 text-[10px] font-medium text-amber-200 transition-colors hover:bg-amber-500/20"
                    >
                      插入 ⟦⟧
                    </button>
                    <button
                      onClick={handleGodInput}
                      disabled={!godInput.trim()}
                      className="rounded-lg bg-gradient-to-r from-amber-600 to-orange-500 px-4 py-1.5 text-[10px] font-bold text-white shadow-md transition-all hover:scale-105 hover:from-amber-500 hover:to-orange-400 disabled:cursor-not-allowed disabled:opacity-40 disabled:hover:scale-100"
                    >
                      预览指令
                    </button>
                  </div>
                </div>
                {godPreview && (
                  <div className="mt-3 animate-fadeInUp rounded-xl border border-amber-400/30 bg-black/40 p-3.5 text-xs shadow-lg backdrop-blur-md">
                    <p className="text-amber-100 leading-relaxed">{godPreview.summary}</p>
                    {godPreview.requires_confirmation && (
                      <p className="mt-2 text-[10px] font-bold text-rose-400">
                        ⚠ 警告：此高风险操作需要确认。
                      </p>
                    )}
                    <div className="mt-3 flex gap-2">
                      <button
                        onClick={confirmGodBatch}
                        className="rounded-lg bg-amber-600 px-4 py-1.5 font-bold text-white shadow-md transition-colors hover:bg-amber-500"
                      >
                        确认执行
                      </button>
                      <button
                        onClick={cancelGodBatch}
                        className="rounded-lg border border-white/10 bg-white/5 px-4 py-1.5 font-medium text-zinc-300 transition-colors hover:bg-white/10"
                      >
                        取消
                      </button>
                    </div>
                  </div>
                )}
              </section>
            )}

            {/* Pending Effects */}
            {effects.length > 0 && (
              <section className="rounded-xl border border-indigo-500/20 bg-indigo-950/10 p-4 lg:col-span-2">
                <h3 className="flex items-center gap-2 text-xs font-bold text-indigo-200">
                  <div className="h-1.5 w-1.5 rounded-full bg-indigo-400 animate-pulse"></div>
                  待处理效果 ({effects.length})
                </h3>
                <div className="mt-3 grid gap-2 sm:grid-cols-2">
                  {effects.map((effect) => (
                    <div
                      key={effect.id}
                      className="flex items-center justify-between rounded-lg border border-indigo-500/20 bg-black/30 px-3 py-2 text-xs backdrop-blur-sm"
                    >
                      <span className="font-medium text-indigo-100">{effect.capability}</span>
                      <div className="flex items-center gap-3">
                        <span className={`text-[10px] font-bold uppercase tracking-wider ${
                          effect.status === 'failed' ? 'text-rose-400' :
                          effect.status === 'running' ? 'text-emerald-400' :
                          'text-indigo-300/70'
                        }`}>
                          {effect.status}
                        </span>
                        {effect.status === "failed" && (
                          <button onClick={() => handleRetryEffect(effect.id)} className="text-[10px] font-medium text-indigo-300 hover:text-indigo-100">
                            重试
                          </button>
                        )}
                        {(effect.status === "pending" || effect.status === "running") && (
                          <button onClick={() => handleCancelEffect(effect.id)} className="text-[10px] font-medium text-rose-300 hover:text-rose-100">
                            取消
                          </button>
                        )}
                      </div>
                    </div>
                  ))}
                </div>
              </section>
            )}
          </div>
        </details>
      </main>
    </div>
  );
}

export default StardustActivityPanel;
