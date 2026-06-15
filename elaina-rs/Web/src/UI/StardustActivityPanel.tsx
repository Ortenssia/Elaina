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

import { useState, useEffect, useCallback, type ComponentType } from "react";
import activityProtocol, {
  type ActivityInstanceView,
  type ActionIntentPayload,
  type EventProjection,
  type ActionSchemaView,
  type GodPreview,
  type EffectView,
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
}

// ── Component ────────────────────────────────────────────────────

export function StardustActivityPanel({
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

  useEffect(() => {
    refreshView();
    const interval = setInterval(refreshView, 5000);
    return () => clearInterval(interval);
  }, [refreshView]);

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
      await refreshView();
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
      await activityProtocol.transitionLifecycle(instanceId, "running");
      await refreshView();
    } catch (e) {
      setError(String(e));
    }
  };

  // ── Action submission ──────────────────────────────────────────

  const submitAction = async (schemaId: string) => {
    if (!view) return;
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
        await refreshView();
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
        await refreshView();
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

  // ── Loading ────────────────────────────────────────────────────

  if (loading) {
    return (
      <div className="flex h-full items-center justify-center rounded-3xl border border-white/10 bg-[#100a18] text-sm tracking-[0.2em] text-violet-200">
        正在读取权威对局...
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

  if (Renderer) {
    return (
      <div className="flex h-full min-h-0 flex-col overflow-hidden rounded-3xl border border-violet-300/15 bg-[#0d0814] shadow-[0_24px_80px_rgba(0,0,0,0.5)]">
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-white/10 bg-[#151020] px-5 py-3">
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <span className="truncate text-sm font-bold text-violet-100">
                权威狼人杀 · 标准七人局
              </span>
              <span
                className="rounded-full px-2 py-0.5 text-[10px] font-bold text-white"
                style={{ backgroundColor: lifecycleColor(view.lifecycle_state) }}
              >
                {lifecycleLabel(view.lifecycle_state)}
              </span>
              {view.is_god_modified && (
                <span className="rounded-full border border-amber-300/30 bg-amber-300/10 px-2 py-0.5 text-[10px] text-amber-200">
                  GOD 已修改
                </span>
              )}
            </div>
            <div className="mt-1 truncate text-[10px] text-zinc-500">
              {view.cartridge_id} · {view.participants.length} 名参与者
            </div>
          </div>

          <div className="flex items-center gap-2">
            {view.lifecycle_state === "draft" && (
              <button
                onClick={() => activityProtocol.transitionLifecycle(instanceId, "lobby").then(refreshView)}
                className="rounded-lg border border-violet-300/20 bg-violet-400/10 px-3 py-1.5 text-xs font-bold text-violet-100 hover:bg-violet-400/20"
              >
                打开房间
              </button>
            )}
            {view.lifecycle_state === "lobby" && (
              <button
                onClick={startActivity}
                className="rounded-lg bg-gradient-to-r from-rose-600 to-orange-500 px-4 py-1.5 text-xs font-bold text-white shadow-lg shadow-rose-950/40 hover:from-rose-500 hover:to-orange-400"
              >
                开始对局
              </button>
            )}
            {view.lifecycle_state === "running" && (
              <button
                onClick={pauseActivity}
                className="rounded-lg border border-amber-300/20 bg-amber-300/10 px-3 py-1.5 text-xs font-bold text-amber-100 hover:bg-amber-300/20"
              >
                暂停
              </button>
            )}
            {view.lifecycle_state === "paused" && (
              <button
                onClick={resumeActivity}
                className="rounded-lg bg-emerald-600 px-3 py-1.5 text-xs font-bold text-white hover:bg-emerald-500"
              >
                继续
              </button>
            )}
            <button
              onClick={createCheckpoint}
              className="rounded-lg border border-white/10 bg-white/5 px-3 py-1.5 text-xs text-zinc-300 hover:bg-white/10"
            >
              保存检查点
            </button>
          </div>
        </div>

        {error && (
          <div className="flex items-center justify-between border-b border-rose-400/20 bg-rose-950/40 px-5 py-2 text-xs text-rose-100">
            <span>{error}</span>
            <button onClick={() => setError(null)} className="px-2 text-rose-200 hover:text-white">
              关闭
            </button>
          </div>
        )}

        <main className="min-h-0 flex-1 overflow-y-auto p-4 md:p-5">
          <Renderer
            schemas={view.legal_schemas}
            projection={view.cartridge_projection}
            submitAction={submitRendererAction}
            recentEvents={view.recent_events}
          />

          <details className="mt-4 overflow-hidden rounded-2xl border border-white/10 bg-white/[0.025]">
            <summary className="cursor-pointer list-none px-4 py-3 text-xs font-bold text-zinc-300 hover:bg-white/5">
              高级工具与对局记录
              <span className="ml-2 font-normal text-zinc-500">
                参与者、事件、GOD 与效果
              </span>
            </summary>
            <div className="grid gap-4 border-t border-white/10 p-4 lg:grid-cols-2">
              <section className="rounded-xl border border-white/10 bg-black/20 p-4">
                <h3 className="text-xs font-bold text-violet-200">
                  参与者 ({view.participants.length})
                </h3>
                <div className="mt-3 grid grid-cols-2 gap-2 text-[11px]">
                  {view.participants.map((participant) => (
                    <div
                      key={participant.id}
                      className={`rounded-lg border px-3 py-2 ${
                        participant.id === participantId
                          ? "border-violet-300/30 bg-violet-400/10 text-violet-100"
                          : "border-white/10 bg-white/[0.03] text-zinc-300"
                      }`}
                    >
                      <div className="font-bold">{participant.display_name}</div>
                      <div className="mt-0.5 text-zinc-500">
                        {participant.controller_kind}
                        {participant.team ? ` · ${participant.team}` : ""}
                      </div>
                    </div>
                  ))}
                </div>
              </section>

              <section className="rounded-xl border border-white/10 bg-black/20 p-4">
                <h3 className="text-xs font-bold text-violet-200">最近事件</h3>
                <div className="mt-3 max-h-44 space-y-2 overflow-y-auto">
                  {view.recent_events.length === 0 ? (
                    <p className="text-[11px] text-zinc-500">暂无事件。</p>
                  ) : (
                    view.recent_events.slice(-8).reverse().map((event) => (
                      <div
                        key={event.event_id}
                        className="flex items-center gap-2 rounded-lg border border-white/5 bg-white/[0.025] px-3 py-2 text-[10px] text-zinc-400"
                      >
                        <span className="text-zinc-600">#{event.sequence}</span>
                        <span className="font-bold text-zinc-200">{event.schema_id}</span>
                        <span>{event.actor}</span>
                      </div>
                    ))
                  )}
                </div>
              </section>

              {!isObserver && (
                <section className="rounded-xl border border-amber-300/15 bg-amber-950/10 p-4 lg:col-span-2">
                  <h3 className="text-xs font-bold text-amber-100">GOD Authority</h3>
                  <div className="mt-3 flex flex-wrap gap-2">
                    <textarea
                      value={godInput}
                      onChange={(event) => setGodInput(event.target.value)}
                      placeholder="⟦god command⟧"
                      rows={2}
                      className="min-w-0 flex-1 resize-y rounded-lg border border-white/10 bg-black/30 px-3 py-2 text-xs text-zinc-100 outline-none focus:border-amber-300/40"
                    />
                    <button
                      onClick={insertGodDelimiter}
                      className="rounded-lg border border-white/10 bg-white/5 px-3 text-xs text-zinc-300 hover:bg-white/10"
                    >
                      插入 ⟦⟧
                    </button>
                    <button
                      onClick={handleGodInput}
                      disabled={!godInput.trim()}
                      className="rounded-lg bg-amber-600 px-4 text-xs font-bold text-white hover:bg-amber-500 disabled:cursor-not-allowed disabled:opacity-40"
                    >
                      预览
                    </button>
                  </div>
                  {godPreview && (
                    <div className="mt-3 rounded-lg border border-amber-300/20 bg-black/20 p-3 text-xs text-amber-50">
                      <p>{godPreview.summary}</p>
                      <div className="mt-3 flex gap-2">
                        <button
                          onClick={confirmGodBatch}
                          className="rounded-lg bg-amber-600 px-3 py-1.5 font-bold text-white hover:bg-amber-500"
                        >
                          确认执行
                        </button>
                        <button
                          onClick={cancelGodBatch}
                          className="rounded-lg border border-white/10 px-3 py-1.5 text-zinc-300 hover:bg-white/5"
                        >
                          取消
                        </button>
                      </div>
                    </div>
                  )}
                </section>
              )}

              {effects.length > 0 && (
                <section className="rounded-xl border border-cyan-300/15 bg-cyan-950/10 p-4 lg:col-span-2">
                  <h3 className="text-xs font-bold text-cyan-100">
                    待处理效果 ({effects.length})
                  </h3>
                  <div className="mt-3 space-y-2">
                    {effects.map((effect) => (
                      <div
                        key={effect.id}
                        className="flex items-center justify-between rounded-lg border border-white/10 bg-black/20 px-3 py-2 text-xs"
                      >
                        <span className="text-zinc-200">{effect.capability}</span>
                        <div className="flex items-center gap-2">
                          <span className="text-zinc-500">{effect.status}</span>
                          {effect.status === "failed" && (
                            <button onClick={() => handleRetryEffect(effect.id)} className="text-cyan-200">
                              重试
                            </button>
                          )}
                          {(effect.status === "pending" || effect.status === "running") && (
                            <button onClick={() => handleCancelEffect(effect.id)} className="text-rose-200">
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

  // ── Main render ────────────────────────────────────────────────

  return (
    <div className="stardust-activity-panel">
      {/* Header */}
      <div className="stardust-header">
        <h2>{view.cartridge_id}</h2>
        <span
          className="stardust-lifecycle-badge"
          style={{ backgroundColor: lifecycleColor(view.lifecycle_state) }}
        >
          {lifecycleLabel(view.lifecycle_state)}
        </span>
        {view.is_god_modified && (
          <span className="stardust-god-badge" title="GOD modified">✦</span>
        )}
      </div>

      {/* Error */}
      {error && (
        <div className="stardust-error-bar">
          {error}
          <button onClick={() => setError(null)}>✕</button>
        </div>
      )}

      {/* Lifecycle controls */}
      <div className="stardust-controls">
        <h3>Lifecycle</h3>
        <div className="stardust-button-row">
          {view.lifecycle_state === "draft" && (
            <button onClick={() => activityProtocol.transitionLifecycle(instanceId, "lobby").then(refreshView)}>
              Open Lobby
            </button>
          )}
          {view.lifecycle_state === "lobby" && (
            <button onClick={startActivity}>Start</button>
          )}
          {view.lifecycle_state === "running" && (
            <button onClick={pauseActivity}>Pause</button>
          )}
          {view.lifecycle_state === "paused" && (
            <button onClick={resumeActivity}>Resume</button>
          )}
          <button onClick={createCheckpoint}>Checkpoint</button>
        </div>
      </div>

      {/* Participants */}
      <div className="stardust-participants">
        <h3>Participants ({view.participants.length})</h3>
        <ul>
          {view.participants.map((p) => (
            <li key={p.id} className={p.id === participantId ? "stardust-current-participant" : ""}>
              <strong>{p.display_name}</strong>
              <span className="stardust-controller-label"> ({p.controller_kind})</span>
              {p.team && <span className="stardust-team-label"> [{p.team}]</span>}
              {p.id === participantId && <span className="stardust-you-label"> ← you</span>}
            </li>
          ))}
        </ul>
        {view.observers.length > 0 && (
          <>
            <h4>Observers ({view.observers.length})</h4>
            <ul>
              {view.observers.map((o) => (
                <li key={o.id}>{o.display_name}</li>
              ))}
            </ul>
          </>
        )}
      </div>

      {/* Active window */}
      {!isObserver && (renderer || (view.active_window && view.lifecycle_state === "running")) && (
        <div className="stardust-action-window">
          {view.active_window && view.lifecycle_state === "running" && (
            <h3>
              Action Window: {view.active_window.mode}
              {view.active_window.participants.length > 0 && (
                <span className="stardust-window-participants">
                  {" "}— {view.active_window.participants.join(", ")}
                </span>
              )}
            </h3>
          )}

          {/* Custom renderer or generic form */}
          <div className="stardust-action-form">
              <select
                className="stardust-schema-select"
                onChange={(e) => {
                  const schema = view.legal_schemas.find((s) => s.id === e.target.value);
                  if (schema) {
                    setActionPayload(JSON.stringify(schema.payload_schema, null, 2));
                  }
                }}
                defaultValue=""
              >
                <option value="" disabled>Select action...</option>
                {view.legal_schemas.map((s) => (
                  <option key={s.id} value={s.id}>{s.description}</option>
                ))}
              </select>
              <textarea
                className="stardust-payload-input"
                value={actionPayload}
                onChange={(e) => setActionPayload(e.target.value)}
                rows={4}
                placeholder='{"key": "value"}'
              />
              <div className="stardust-button-row">
                {view.legal_schemas.map((schema) => (
                  <button
                    key={schema.id}
                    onClick={() => submitAction(schema.id)}
                    title={schema.description}
                  >
                    {schema.id}
                  </button>
                ))}
              </div>
          </div>
        </div>
      )}

      {/* Observer notice */}
      {isObserver && (
        <div className="stardust-observer-notice">
          Read-only observer — action submission is disabled.
        </div>
      )}

      {/* Recent events */}
      {view.recent_events.length > 0 && (
        <div className="stardust-events">
          <h3>Recent Events</h3>
          <div className="stardust-event-list">
            {view.recent_events.map((evt, i) => (
              <div key={evt.event_id || i} className="stardust-event-entry">
                <span className="stardust-event-seq">#{evt.sequence}</span>
                <span className="stardust-event-actor">{evt.actor}</span>
                <span className="stardust-event-schema">{evt.schema_id}</span>
                {evt.has_terminal_result && <span className="stardust-terminal-mark">■</span>}
                {evt.visible_cartridge_events.length > 0 && (
                  <div className="stardust-cartridge-events">
                    {evt.visible_cartridge_events.map((ce, j) => (
                      <span key={j} className="stardust-cartridge-event">
                        [{ce.kind}]
                      </span>
                    ))}
                  </div>
                )}
              </div>
            ))}
          </div>
        </div>
      )}

      {/* GOD Input */}
      {!isObserver && (
        <div className="stardust-god-section">
          <h3>GOD Authority</h3>
          <div className="stardust-god-input-row">
            <textarea
              className="stardust-god-textarea"
              value={godInput}
              onChange={(e) => setGodInput(e.target.value)}
              placeholder="⟦god command⟧"
              rows={2}
            />
            <button onClick={insertGodDelimiter} title="Insert ⟦⟧">⟦⟧</button>
            <button onClick={handleGodInput} disabled={!godInput.trim()}>Preview</button>
          </div>
          {godPreview && (
            <div className="stardust-god-preview">
              <p>{godPreview.summary}</p>
              {godPreview.requires_confirmation && (
                <p className="stardust-god-warning">⚠ This action requires confirmation.</p>
              )}
              <div className="stardust-button-row">
                <button className="stardust-confirm-btn" onClick={confirmGodBatch}>
                  Confirm GOD
                </button>
                <button className="stardust-cancel-btn" onClick={cancelGodBatch}>
                  Cancel
                </button>
              </div>
            </div>
          )}
        </div>
      )}

      {/* Effects */}
      {effects.length > 0 && (
        <div className="stardust-effects">
          <h3>Pending Effects ({effects.length})</h3>
          <div className="stardust-effect-list">
            {effects.map((eff) => (
              <div key={eff.id} className="stardust-effect-entry">
                <span className="stardust-effect-capability">{eff.capability}</span>
                <span className={`stardust-effect-status stardust-effect-${eff.status}`}>
                  {eff.status}
                </span>
                {eff.status === "failed" && (
                  <button onClick={() => handleRetryEffect(eff.id)}>Retry</button>
                )}
                {(eff.status === "pending" || eff.status === "running") && (
                  <button onClick={() => handleCancelEffect(eff.id)}>Cancel</button>
                )}
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}

export default StardustActivityPanel;
