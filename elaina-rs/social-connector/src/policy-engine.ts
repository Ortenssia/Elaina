// ── Policy Engine ──────────────────────────────────────────────────────
// Enforces allowlist, rate-limit, and outbound policy for a connector.
// Policy is loaded at startup and treated as immutable for the session.

import type {
  ConnectorPolicyConfig,
  ParsedSocialCommand,
  SlashCommand,
  SocialCommandCategory,
  SocialInboundEvent,
} from './types.js';

// ── Rate-limit state ──────────────────────────────────────────────────

interface RateWindow {
  /** Unix-ms timestamps of messages in the current window */
  timestamps: number[];
}

/**
 * Sliding-window rate limiter.
 * Tracks message arrivals per time window and rejects when exceeded.
 */
class RateLimiter {
  private senderWindows = new Map<string, RateWindow>();
  private conversationWindows = new Map<string, RateWindow>();
  private codingWindows = new Map<string, RateWindow>();

  constructor(
    private messagesPerMinute: number,
    private codingCommandsPerHour: number
  ) {}

  /** Check whether an inbound event is within the shared message limits. */
  checkInbound(senderId: string, conversationId: string): boolean {
    const now = Date.now();
    const oneMinute = 60_000;

    // Per-sender rate limit (1-minute window)
    if (!this.checkWindow(this.senderWindows, senderId, now - oneMinute, this.messagesPerMinute, now)) {
      return false;
    }

    // Per-conversation rate limit (1-minute window)
    if (!this.checkWindow(this.conversationWindows, conversationId, now - oneMinute, this.messagesPerMinute, now)) {
      return false;
    }

    return true;
  }

  /** Check the narrower per-sender coding-command limit. */
  checkCoding(senderId: string): boolean {
    const now = Date.now();
    return this.checkWindow(
      this.codingWindows,
      senderId,
      now - 3_600_000,
      this.codingCommandsPerHour,
      now
    );
  }

  private checkWindow(
    windows: Map<string, RateWindow>,
    key: string,
    cutoff: number,
    limit: number,
    now: number
  ): boolean {
    let window = windows.get(key);
    if (!window) {
      window = { timestamps: [] };
      windows.set(key, window);
    }

    // Evict expired timestamps
    window.timestamps = window.timestamps.filter((t) => t > cutoff);

    if (window.timestamps.length >= limit) {
      return false; // rate limited
    }

    window.timestamps.push(now);
    return true;
  }

  /** Clean up stale entries to prevent memory leaks. */
  cleanup(): void {
    const cutoff = Date.now() - 3_600_000; // 1 hour ago
    for (const windows of [this.senderWindows, this.conversationWindows, this.codingWindows]) {
      for (const [key, window] of windows) {
        window.timestamps = window.timestamps.filter((t) => t > cutoff);
        if (window.timestamps.length === 0) {
          windows.delete(key);
        }
      }
    }
  }
}

// ── Policy engine ──────────────────────────────────────────────────────

export interface PolicyDecision {
  allowed: boolean;
  reason: string;
}

export class PolicyEngine {
  private rateLimiter: RateLimiter;

  constructor(private policy: ConnectorPolicyConfig) {
    this.rateLimiter = new RateLimiter(
      policy.rate_limits.messages_per_minute,
      policy.rate_limits.coding_commands_per_hour
    );
  }

  /** Check whether a connector is enabled. */
  isEnabled(): boolean {
    return this.policy.enabled;
  }

  /** Check if a sender is in the allowlist. */
  isSenderAllowed(senderId: string): PolicyDecision {
    if (this.policy.allowed_senders.length === 0) {
      return { allowed: false, reason: 'sender_allowlist_required' };
    }
    if (this.policy.allowed_senders.includes('*')) {
      return { allowed: true, reason: 'explicit_open_sender_policy' };
    }
    if (this.policy.allowed_senders.includes(senderId)) {
      return { allowed: true, reason: 'sender_in_allowlist' };
    }
    return { allowed: false, reason: `Sender '${senderId}' is not in allowlist` };
  }

  /** Check if a conversation is in the allowlist. */
  isConversationAllowed(conversationId: string): PolicyDecision {
    if (this.policy.allowed_conversations.length === 0) {
      return { allowed: false, reason: 'conversation_allowlist_required' };
    }
    if (this.policy.allowed_conversations.includes('*')) {
      return { allowed: true, reason: 'explicit_open_conversation_policy' };
    }
    if (this.policy.allowed_conversations.includes(conversationId)) {
      return { allowed: true, reason: 'conversation_in_allowlist' };
    }
    return {
      allowed: false,
      reason: `Conversation '${conversationId}' is not in allowlist`,
    };
  }

  /** Check if a command category is allowed. */
  isCommandAllowed(command: SlashCommand): PolicyDecision {
    const mappedCommands: Record<SlashCommand, SocialCommandCategory | null> = {
      elaina: 'dialogue',
      coding: 'coding_start',
      status: 'coding_status',
      approve: 'coding_approve',
      cancel: 'coding_cancel',
      reject: null,
      diff: null,
      help: null,
    };

    const category = mappedCommands[command];
    if (category === null) {
      // Informational commands (reject, diff, help) are always allowed
      return { allowed: true, reason: 'informational_command' };
    }
    if (this.policy.allowed_commands.includes(category)) {
      return { allowed: true, reason: 'command_in_allowlist' };
    }
    return {
      allowed: false,
      reason: `Command category '${category}' is not allowed for this connector`,
    };
  }

  /** Check shared inbound limits before persisting an observed event. */
  checkInboundRateLimit(senderId: string, conversationId: string): PolicyDecision {
    if (this.rateLimiter.checkInbound(senderId, conversationId)) {
      return { allowed: true, reason: 'within_rate_limit' };
    }
    return {
      allowed: false,
      reason: `Rate limit exceeded for sender '${senderId}'`,
    };
  }

  /** Gate an inbound event before it is written to the bounded inbox. */
  evaluateInbound(event: SocialInboundEvent): PolicyDecision {
    if (!this.isEnabled()) {
      return { allowed: false, reason: 'connector_disabled' };
    }

    const senderCheck = this.isSenderAllowed(event.sender_id);
    if (!senderCheck.allowed) return senderCheck;

    const conversationCheck = this.isConversationAllowed(event.conversation_id);
    if (!conversationCheck.allowed) return conversationCheck;

    return this.checkInboundRateLimit(event.sender_id, event.conversation_id);
  }

  /** Gate command execution after the same event has already been observed. */
  evaluateCommand(command: ParsedSocialCommand): PolicyDecision {
    if (this.policy.access_mode !== 'command_bridge') {
      return { allowed: false, reason: 'observe_only_mode' };
    }
    const commandCheck = this.isCommandAllowed(command.command);
    if (!commandCheck.allowed) return commandCheck;

    if (command.command === 'coding' && !this.rateLimiter.checkCoding(command.sender_id)) {
      return {
        allowed: false,
        reason: `Coding rate limit exceeded for sender '${command.sender_id}'`,
      };
    }

    return { allowed: true, reason: 'all_checks_passed' };
  }

  /** Current connector access mode. */
  getAccessMode() {
    return this.policy.access_mode;
  }

  /** Get the outbound policy for determining draft requirements. */
  getOutboundPolicy() {
    return this.policy.outbound_policy;
  }

  /** Get the memory policy for long-term memory decisions. */
  getMemoryPolicy() {
    return this.policy.memory_policy;
  }

  /** Periodic cleanup of stale rate-limit windows. */
  cleanup(): void {
    this.rateLimiter.cleanup();
  }
}
