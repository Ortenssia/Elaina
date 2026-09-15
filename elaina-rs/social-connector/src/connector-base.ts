// ── Connector Base ─────────────────────────────────────────────────────
// Abstract base class for social platform connectors.
// Each platform (QQ, Discord, Telegram, etc.) implements the abstract
// methods to handle platform-specific protocol details.
//
// The base class provides:
//   - Policy enforcement (allowlist, rate limits, command filter)
//   - Health reporting (periodic status push to PC Elaina)
//   - Command parsing (slash commands → MobileCommandEnvelope)
//   - Event normalization (platform raw → SocialInboundEvent)

import type {
  ConnectorPolicyConfig,
  MobileCommandEnvelope,
  ParsedSocialCommand,
  SlashCommand,
  SocialAuditAction,
  SocialInboundEvent,
  SocialOutboundDraft,
} from './types.js';
import { HealthReporter } from './health-reporter.js';
import { PolicyEngine } from './policy-engine.js';
import { ReplayProtector } from './replay-protector.js';
import type { PlatformSecrets } from './secret-loader.js';

const DEFAULT_CODING_ADAPTER = 'codex';

// ── Connector interface ───────────────────────────────────────────────

export interface SocialConnector {
  /** Human-readable connector name for logging. */
  readonly name: string;

  /** Unique connector id (e.g. "qq_bot_elaina_lab"). */
  readonly connectorId: string;

  /** Platform key (e.g. "qq"). */
  readonly platform: string;

  /** Start the connector: connect to platform, begin receiving events. */
  start(): Promise<void>;

  /** Stop the connector gracefully. */
  stop(): Promise<void>;

  /** Send an approved outbound message. */
  sendMessage(draft: SocialOutboundDraft): Promise<void>;

  /** Get connector health. */
  getHealth(): ReturnType<HealthReporter['getHealth']>;
}

// ── Abstract base class ───────────────────────────────────────────────

export abstract class BaseConnector implements SocialConnector {
  abstract readonly name: string;
  readonly connectorId: string;
  readonly platform: string;

  protected policyEngine: PolicyEngine;
  protected health: HealthReporter;
  protected replayProtector: ReplayProtector;
  private healthInterval: ReturnType<typeof setInterval> | null = null;
  private cleanupInterval: ReturnType<typeof setInterval> | null = null;

  constructor(
    policy: ConnectorPolicyConfig,
    protected secrets: PlatformSecrets,
    protected runtimeUrl: string,
    connectorId: string,
    platform: string
  ) {
    this.connectorId = connectorId;
    this.platform = platform;
    this.policyEngine = new PolicyEngine(policy);
    this.health = new HealthReporter(
      this.connectorId,
      this.platform,
      policy.enabled,
      policy.access_mode,
      runtimeUrl + '/mobile/command',
      this.authToken
    );
    // Replay protection: 10-minute sliding window, cleanup every 5 minutes
    this.replayProtector = new ReplayProtector(10 * 60 * 1000);
  }

  // ── Subclass hooks ──────────────────────────────────────────────────

  /** Connect to the platform and start listening for events. */
  protected abstract connect(): Promise<void>;

  /** Disconnect from the platform. */
  protected abstract disconnect(): Promise<void>;

  /** Send a message through the platform's API. */
  protected abstract platformSend(draft: SocialOutboundDraft): Promise<void>;

  // ── Public API ──────────────────────────────────────────────────────

  async start(): Promise<void> {
    if (!this.policyEngine.isEnabled()) {
      console.log(`[${this.name}] Connector is disabled by policy, skipping start`);
      return;
    }

    this.health.start();
    this.healthInterval = this.health.startPeriodicReporting();
    // Clean up stale rate-limit windows and replay-protection entries every 5 minutes
    this.cleanupInterval = setInterval(() => {
      this.policyEngine.cleanup();
      this.replayProtector.cleanup();
    }, 300_000);

    await this.connect();
    console.log(`[${this.name}] Connector started`);
  }

  async stop(): Promise<void> {
    if (this.healthInterval) {
      clearInterval(this.healthInterval);
      this.healthInterval = null;
    }
    if (this.cleanupInterval) {
      clearInterval(this.cleanupInterval);
      this.cleanupInterval = null;
    }
    this.health.stop();
    await this.disconnect();
    console.log(`[${this.name}] Connector stopped`);
  }

  async sendMessage(draft: SocialOutboundDraft): Promise<void> {
    await this.platformSend(draft);
    this.health.recordOutbound();
  }

  getHealth() {
    return this.health.getHealth();
  }

  // ── Command parsing ─────────────────────────────────────────────────

  /**
   * Parse a slash command from message text.
   * Returns null if the message doesn't start with a known slash command.
   */
  protected parseCommand(text: string): SlashCommand | null {
    const trimmed = text.trim();
    if (!trimmed.startsWith('/')) return null;

    const spaceIndex = trimmed.indexOf(' ');
    const cmdPart = spaceIndex > 0 ? trimmed.substring(1, spaceIndex) : trimmed.substring(1);
    const cmd = cmdPart.toLowerCase();

    const validCommands: SlashCommand[] = [
      'elaina', 'coding', 'status', 'approve', 'reject', 'cancel', 'diff', 'help',
    ];
    return validCommands.includes(cmd as SlashCommand) ? (cmd as SlashCommand) : null;
  }

  /**
   * Extract the argument text after the slash command.
   * Example: "/coding fix the tests" → "fix the tests"
   */
  protected parseArgument(text: string): string {
    const trimmed = text.trim();
    const spaceIndex = trimmed.indexOf(' ');
    return spaceIndex > 0 ? trimmed.substring(spaceIndex + 1).trim() : '';
  }

  /**
   * Parse `/coding [adapter] <request>`.
   *
   * Codex remains the default because the first social-account route is meant
   * to prove a small, predictable control surface before broad adapter routing.
   */
  protected parseCodingArgument(argument: string): { adapter: string; request: string } {
    const trimmed = argument.trim();
    const [first, ...rest] = trimmed.split(/\s+/);

    if (first === 'codex' || first === 'claude_code' || first === 'claude' || first === 'fake') {
      return {
        adapter: first === 'claude' ? 'claude_code' : first,
        request: rest.join(' ').trim(),
      };
    }

    return { adapter: DEFAULT_CODING_ADAPTER, request: trimmed };
  }

  /**
   * Approval IDs produced by the coding-agent store use
   * `<session_id>:<action_kind>:<sequence>`. Social `/approve` and `/reject`
   * commands only carry the approval id, so recover the fields the backend
   * command handler requires.
   */
  protected parseApprovalReference(argument: string): {
    approvalId: string;
    sessionId: string;
    actionKind: string;
  } {
    const approvalId = argument.trim();
    const parts = approvalId.split(':');

    return {
      approvalId,
      sessionId: parts.length >= 2 ? parts[0] : '',
      actionKind: parts.length >= 2 ? parts[1] : 'dangerous_command',
    };
  }

  // ── Event processing pipeline ───────────────────────────────────────

  /**
   * Process an inbound event through the full pipeline:
   *   parse → policy check → normalize → dispatch to runtime
   *
   * Called by subclasses when a new platform message arrives.
   */
  protected async processInboundEvent(
    event: SocialInboundEvent
  ): Promise<{ dispatched: boolean; reason: string }> {
    this.health.recordEvent();

    // ── Replay protection ──────────────────────────────────────
    if (this.replayProtector.isDuplicate(event.event_id)) {
      console.warn(`[${this.name}] Replay detected: event ${event.event_id}`);
      return { dispatched: false, reason: 'replay_detected' };
    }
    this.replayProtector.record(event.event_id);

    // ── Timestamp freshness check (5 minute drift limit) ──────
    const eventTime = new Date(event.received_at).getTime();
    const now = Date.now();
    const drift = Math.abs(now - eventTime);
    if (drift > 5 * 60 * 1000) {
      console.warn(
        `[${this.name}] Event ${event.event_id} timestamp drift too large: ${Math.round(drift / 1000)}s`
      );
      return { dispatched: false, reason: 'timestamp_drift_exceeded' };
    }

    if (event.text.length > 2_000) {
      return { dispatched: false, reason: 'message_too_long' };
    }

    // 0. Allowlist and shared inbound rate limit. Empty allowlists fail closed.
    const inboundDecision = this.policyEngine.evaluateInbound(event);
    if (!inboundDecision.allowed) {
      console.log(
        `[${this.name}] Policy denied event from ${event.sender_id}: ${inboundDecision.reason}`
      );
      return { dispatched: false, reason: inboundDecision.reason };
    }

    // 1. Persist the fresh, authorized event before any command decision. The
    // runtime bounds this inbox and keeps it out of long-term memory by default.
    try {
      await this.ingestEventToRuntime(event);
    } catch (err) {
      this.health.setError(`Event ingestion failed: ${(err as Error).message}`);
      return {
        dispatched: false,
        reason: `ingest_error: ${(err as Error).message}`,
      };
    }

    if (this.policyEngine.getAccessMode() === 'observe_only') {
      this.health.setError(null);
      return { dispatched: false, reason: 'observed_to_inbox' };
    }

    // 2. Check if this is a command message.
    const commandType = this.parseCommand(event.text);

    if (!commandType) {
      return { dispatched: false, reason: 'observed_not_a_command' };
    }

    // 3. Build parsed command
    const parsed: ParsedSocialCommand = {
      event_id: event.event_id,
      platform: event.platform,
      connector_id: event.connector_id,
      conversation_id: event.conversation_id,
      conversation_type: event.conversation_type,
      sender_id: event.sender_id,
      sender_display: event.sender_display,
      command: commandType,
      argument: this.parseArgument(event.text),
      received_at: event.received_at,
    };

    // 4. Command policy evaluation. Inbound allowlist/rate checks already ran.
    const decision = this.policyEngine.evaluateCommand(parsed);
    if (!decision.allowed) {
      console.log(
        `[${this.name}] Policy denied command '${commandType}' from ${event.sender_id}: ${decision.reason}`
      );
      return { dispatched: false, reason: decision.reason };
    }

    // 5. Build mobile command envelope and dispatch
    const envelope = this.buildEnvelope(parsed);
    try {
      await this.dispatchToRuntime(envelope);
      this.health.recordDispatch();
      this.health.setError(null);
      return { dispatched: true, reason: 'dispatched_to_runtime' };
    } catch (err) {
      this.health.setError(`Dispatch failed: ${(err as Error).message}`);
      return {
        dispatched: false,
        reason: `dispatch_error: ${(err as Error).message}`,
      };
    }
  }

  /**
   * Build a MobileCommandEnvelope from a parsed social command.
   * Maps slash commands to appropriate runtime targets.
   */
  protected buildEnvelope(parsed: ParsedSocialCommand): MobileCommandEnvelope {
    const { command, argument } = parsed;

    // Map commands to target + kind
    let target: string;
    let kind: string;
    let payload: Record<string, unknown>;

    switch (command) {
      case 'elaina':
        target = 'engine.dialogue';
        kind = 'dialogue_send_text';
        payload = { text: argument };
        break;

      case 'coding':
        const coding = this.parseCodingArgument(argument);
        target = 'capability.coding_agent_start_session';
        kind = 'coding_agent_start_session';
        payload = { goal: coding.request, adapter: coding.adapter };
        break;

      case 'status':
        target = 'runtime.elaina';
        kind = 'settings_read';
        payload = argument
          ? { scope: 'coding_agent_session', id: argument }
          : { scope: 'coding_agent_sessions' };
        break;

      case 'approve':
        const approval = this.parseApprovalReference(argument);
        target = 'capability.coding_agent_approve_step';
        kind = 'coding_agent_approve_step';
        payload = {
          session_id: approval.sessionId,
          adapter: DEFAULT_CODING_ADAPTER,
          approval_id: approval.approvalId,
          granted: true,
          action_kind: approval.actionKind,
        };
        break;

      case 'reject':
        const rejection = this.parseApprovalReference(argument);
        target = 'capability.coding_agent_approve_step';
        kind = 'coding_agent_approve_step';
        payload = {
          session_id: rejection.sessionId,
          adapter: DEFAULT_CODING_ADAPTER,
          approval_id: rejection.approvalId,
          granted: false,
          action_kind: rejection.actionKind,
        };
        break;

      case 'cancel':
        target = 'capability.coding_agent_cancel_session';
        kind = 'coding_agent_cancel_session';
        payload = { session_id: argument, adapter: DEFAULT_CODING_ADAPTER };
        break;

      case 'diff':
        target = 'capability.coding_agent_collect_diff';
        kind = 'coding_agent_collect_diff';
        payload = { session_id: argument };
        break;

      case 'help':
        target = 'engine.dialogue';
        kind = 'dialogue_send_text';
        payload = { text: '/help' };
        break;

      default:
        // Should never reach here due to parseCommand validation
        target = 'runtime.elaina';
        kind = 'settings_read';
        payload = { scope: 'status' };
    }

    return {
      protocol_version: 'elaina.backend.v1.0',
      device_id: `social.${parsed.connector_id}`,
      target,
      kind,
      correlation_id: `social_${parsed.event_id}`,
      causation_id: parsed.event_id,
      payload: {
        ...payload,
        requested_from: 'social',
        social_platform: parsed.platform,
        social_connector_id: parsed.connector_id,
        social_conversation_id: parsed.conversation_id,
        social_sender_id: parsed.sender_id,
        social_sender_display: parsed.sender_display,
      },
    };
  }

  /** Get the mobile auth token for authenticating with the runtime. */
  protected get authToken(): string | undefined {
    return process.env.ELAINA_MOBILE_AUTH_TOKEN || undefined;
  }

  /**
   * Dispatch a command envelope to the PC Elaina runtime.
   */
  protected async dispatchToRuntime(envelope: MobileCommandEnvelope): Promise<void> {
    // Attach auth token if configured
    if (this.authToken) {
      envelope.auth_token = this.authToken;
    }

    const headers: Record<string, string> = { 'Content-Type': 'application/json' };
    if (this.authToken) {
      headers['Authorization'] = `Bearer ${this.authToken}`;
    }

    const response = await fetch(this.runtimeUrl + '/mobile/command', {
      method: 'POST',
      headers,
      body: JSON.stringify(envelope),
      signal: AbortSignal.timeout(10_000),
    });

    if (!response.ok) {
      const body = await response.text().catch(() => '');
      throw new Error(
        `Runtime returned HTTP ${response.status}: ${response.statusText}. Body: ${body.substring(0, 200)}`
      );
    }

    const result = await response.json().catch(() => null) as {
      ok?: boolean;
      status?: string;
      error?: { message?: string; code?: string };
    } | null;
    if (result && result.ok === false) {
      throw new Error(
        `Runtime command failed: ${result.error?.message || result.error?.code || result.status || 'unknown error'}`
      );
    }
  }

  /** Persist one authorized event into Elaina's bounded social inbox. */
  protected async ingestEventToRuntime(event: SocialInboundEvent): Promise<void> {
    const envelope: MobileCommandEnvelope = {
      protocol_version: 'elaina.backend.v1.0',
      auth_token: this.authToken,
      device_id: `social.${this.connectorId}`,
      target: 'runtime.elaina',
      kind: 'settings_write',
      correlation_id: `social_ingest_${event.event_id}`,
      causation_id: event.event_id,
      payload: {
        action: 'ingest_social_event',
        event,
      },
    };

    await this.dispatchToRuntime(envelope);
  }

  // ── Audit helper ────────────────────────────────────────────────────

  /**
   * Log an audit event to the connector's audit trail in the runtime.
   */
  protected async logAudit(
    action: SocialAuditAction,
    conversationId: string | undefined,
    senderId: string | undefined,
    referenceId: string | undefined,
    reason: string
  ): Promise<void> {
    try {
      const entry = {
        audit_id: `social_audit_${Date.now()}_${Math.random().toString(36).substring(2, 9)}`,
        connector_id: this.connectorId,
        platform: this.platform,
        action,
        conversation_id: conversationId,
        sender_id: senderId,
        reference_id: referenceId,
        created_at: new Date().toISOString(),
        reason,
      };

      const auditHeaders: Record<string, string> = { 'Content-Type': 'application/json' };
      if (this.authToken) {
        auditHeaders['Authorization'] = `Bearer ${this.authToken}`;
      }

      await fetch(this.runtimeUrl + '/mobile/command', {
        method: 'POST',
        headers: auditHeaders,
        body: JSON.stringify({
          protocol_version: 'elaina.backend.v1.0',
          auth_token: this.authToken,
          device_id: `social.${this.connectorId}`,
          target: 'runtime.elaina',
          kind: 'settings_write',
          payload: {
            action: 'save_social_audit_entry',
            entry,
          },
        }),
        signal: AbortSignal.timeout(5_000),
      });
    } catch {
      // Audit logging failure should not crash connector
      console.warn(`[${this.name}] Failed to log audit entry`);
    }
  }
}
