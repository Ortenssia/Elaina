// ── Normalized DTOs matching Rust interface/social_account.rs ──
// These types form the contract between the TypeScript sidecar and the
// Rust PC Elaina runtime. Changes here must stay in sync.

// ── Schema version ────────────────────────────────────────────────────

export const SOCIAL_EVENT_SCHEMA_VERSION = 1;

// ── Enums ─────────────────────────────────────────────────────────────

export type ExternalVisibility = 'private' | 'group' | 'public';
export type ConversationType = 'dm' | 'group' | 'channel' | 'thread';

// ── Inbound event ─────────────────────────────────────────────────────

export interface SocialEventRisk {
  external_visibility: ExternalVisibility;
  trusted_sender: boolean;
  mentions_elaina: boolean;
}

export interface SocialInboundEvent {
  schema_version: number;
  event_id: string;
  platform: string;
  connector_id: string;
  account_id: string;
  conversation_id: string;
  conversation_type: ConversationType;
  sender_id: string;
  sender_display: string;
  text: string;
  attachments: unknown[];
  received_at: string; // ISO8601
  raw_ref?: string;
  risk: SocialEventRisk;
}

// ── Outbound draft ────────────────────────────────────────────────────

export type SocialApprovalKind =
  | 'social_send_message'
  | 'social_send_coding_reply'
  | 'social_send_broadcast';

export type DraftStatus =
  | 'pending'
  | 'approved'
  | 'rejected'
  | 'sent'
  | 'expired'
  | 'cancelled';

export interface SocialDraftAudit {
  reason: string;
  policy: string;
}

export interface SocialOutboundDraft {
  draft_id: string;
  platform: string;
  connector_id: string;
  conversation_id: string;
  reply_to_event_id?: string;
  text: string;
  visibility: ExternalVisibility;
  requires_approval: boolean;
  approval_kind?: SocialApprovalKind;
  expires_at?: string; // ISO8601
  audit: SocialDraftAudit;
  status: DraftStatus;
}

// ── Slash command ─────────────────────────────────────────────────────

export type SlashCommand =
  | 'elaina'
  | 'coding'
  | 'status'
  | 'approve'
  | 'reject'
  | 'cancel'
  | 'diff'
  | 'help';

export interface ParsedSocialCommand {
  event_id: string;
  platform: string;
  connector_id: string;
  conversation_id: string;
  conversation_type: ConversationType;
  sender_id: string;
  sender_display: string;
  command: SlashCommand;
  argument: string;
  received_at: string;
}

// ── Connector policy ──────────────────────────────────────────────────

export type SocialCommandCategory =
  | 'dialogue'
  | 'coding_start'
  | 'coding_status'
  | 'coding_approve'
  | 'coding_cancel';

export type OutboundPolicy =
  | 'draft_external_messages'
  | 'draft_public_only'
  | 'auto_reply_status_only';

export type SocialMemoryPolicy =
  | 'no_long_term_memory_without_opt_in'
  | 'trusted_private_summary'
  | 'per_conversation_opt_in';

export type SocialAccessMode = 'observe_only' | 'command_bridge';

export interface ConnectorRateLimits {
  messages_per_minute: number;
  coding_commands_per_hour: number;
}

export interface ConnectorPolicyConfig {
  connector_id: string;
  platform: string;
  enabled: boolean;
  access_mode: SocialAccessMode;
  allowed_senders: string[];
  allowed_conversations: string[];
  allowed_commands: SocialCommandCategory[];
  outbound_policy: OutboundPolicy;
  memory_policy: SocialMemoryPolicy;
  rate_limits: ConnectorRateLimits;
}

// ── Connector health ──────────────────────────────────────────────────

export interface ConnectorHealth {
  connector_id: string;
  platform: string;
  running: boolean;
  enabled: boolean;
  access_mode: SocialAccessMode;
  last_connected_at?: string;
  last_event_at?: string;
  events_received: number;
  commands_dispatched: number;
  outbound_sent: number;
  error?: string;
}

// ── Audit entry ───────────────────────────────────────────────────────

export type SocialAuditAction =
  | 'event_received'
  | 'event_rejected'
  | 'command_dispatched'
  | 'draft_created'
  | 'draft_approved'
  | 'draft_rejected'
  | 'outbound_sent'
  | 'outbound_failed'
  | 'connector_started'
  | 'connector_stopped'
  | 'connector_failed'
  | 'rate_limited'
  | 'sender_blocked';

export interface SocialAuditEntry {
  audit_id: string;
  connector_id: string;
  platform: string;
  action: SocialAuditAction;
  conversation_id?: string;
  sender_id?: string;
  reference_id?: string;
  created_at: string;
  reason: string;
  extra?: unknown;
}

// ── Mobile command envelope (sent to PC Elaina) ───────────────────────

export interface MobileCommandEnvelope {
  protocol_version: string;
  id?: string;
  auth_token?: string;
  device_id: string;
  target: string;
  kind: string;
  correlation_id?: string;
  causation_id?: string;
  approved_by?: string;
  payload: Record<string, unknown>;
}
