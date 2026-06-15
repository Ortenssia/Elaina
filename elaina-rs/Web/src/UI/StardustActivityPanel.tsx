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

  // ── Render helpers ─────────────────────────────────────────────

  const lifecycleLabel = (state: string): string => {
    switch (state) {
      case "draft": return "下書き";
      case "lobby": return "ロビー";
      case "running": return "実行中";
      case "paused": return "一時停止";
      case "finished": return "終了";
      case "faulted": return "障害";
      case "abandoned": return "放棄";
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
    return <div className="stardust-loading">Loading...</div>;
  }

  if (!view) {
    return (
      <div className="stardust-error">
        <p>Activity not found: {instanceId}</p>
        <p className="stardust-error-detail">{error}</p>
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
          {Renderer ? (
            <Renderer
              schemas={view.legal_schemas}
              projection={view.cartridge_projection}
              submitAction={async (schemaId, payload) => {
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
                  await refreshView();
                }
              }}
              recentEvents={view.recent_events}
            />
          ) : (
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
          )}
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
