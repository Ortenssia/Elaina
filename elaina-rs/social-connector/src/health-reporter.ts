// ── Health Reporter ────────────────────────────────────────────────────
// Tracks connector health and periodically reports status to the PC Elaina
// runtime via HTTP POST.

import type { ConnectorHealth, SocialAccessMode } from './types.js';

export class HealthReporter {
  private eventsReceived = 0;
  private commandsDispatched = 0;
  private outboundSent = 0;
  private error: string | null = null;
  private running = false;
  private lastEventAt: string | null = null;
  private lastConnectedAt: string | null = null;

  constructor(
    private connectorId: string,
    private platform: string,
    private enabled: boolean,
    private accessMode: SocialAccessMode,
    private reportUrl: string,
    private authToken?: string,
    private reportIntervalMs: number = 30_000
  ) {}

  /** Mark the connector as started. */
  start(): void {
    this.running = true;
    this.lastConnectedAt = new Date().toISOString();
  }

  /** Mark the connector as stopped. */
  stop(): void {
    this.running = false;
  }

  /** Record an inbound event received. */
  recordEvent(): void {
    this.eventsReceived++;
    this.lastEventAt = new Date().toISOString();
  }

  /** Record a command dispatched to the runtime. */
  recordDispatch(): void {
    this.commandsDispatched++;
  }

  /** Record an outbound message sent. */
  recordOutbound(): void {
    this.outboundSent++;
  }

  /** Set the current error state (null clears it). */
  setError(error: string | null): void {
    this.error = error;
  }

  /** Build the current health snapshot. */
  getHealth(): ConnectorHealth {
    return {
      connector_id: this.connectorId,
      platform: this.platform,
      running: this.running,
      enabled: this.enabled,
      access_mode: this.accessMode,
      last_connected_at: this.lastConnectedAt ?? undefined,
      last_event_at: this.lastEventAt ?? undefined,
      events_received: this.eventsReceived,
      commands_dispatched: this.commandsDispatched,
      outbound_sent: this.outboundSent,
      error: this.error ?? undefined,
    };
  }

  /**
   * Start periodic health reporting via HTTP POST to the runtime.
   * Returns the interval handle so the caller can clear it on shutdown.
   */
  startPeriodicReporting(): ReturnType<typeof setInterval> {
    const report = async () => {
      try {
        const health = this.getHealth();
        const headers: Record<string, string> = { 'Content-Type': 'application/json' };
        if (this.authToken) {
          headers['Authorization'] = `Bearer ${this.authToken}`;
        }
        const response = await fetch(this.reportUrl, {
          method: 'POST',
          headers,
          body: JSON.stringify({
            protocol_version: 'elaina.backend.v1.0',
            auth_token: this.authToken,
            device_id: `social.${this.connectorId}`,
            target: 'runtime.elaina',
            kind: 'settings_write',
            payload: {
              action: 'update_connector_status',
              status: health,
            },
          }),
          signal: AbortSignal.timeout(5_000),
        });
        if (!response.ok) {
          console.warn(
            `[health-reporter] Report failed: HTTP ${response.status} ${response.statusText}`
          );
        }
      } catch (err) {
        // Don't crash the connector on health report failure
        console.warn(`[health-reporter] Report error: ${(err as Error).message}`);
      }
    };

    return setInterval(report, this.reportIntervalMs);
  }
}
