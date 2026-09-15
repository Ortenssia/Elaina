#!/usr/bin/env node
// ── Elaina Social Account Agent — Sidecar Entry Point ──────────────────
//
// This is the main entry point for the social connector sidecar process.
// It loads configuration, creates the appropriate platform connector,
// and manages the connector lifecycle.
//
// Usage:
//   node dist/index.js                     # use defaults
//   ELAINA_RUNTIME_URL=http://... node ... # custom runtime URL
//   CONNECTOR_ID=qq_bot_elaina_lab node ... # custom connector id

import 'dotenv/config';
import type { ConnectorPolicyConfig, SocialAccessMode } from './types.js';
import { QQConnector } from './platforms/qq.js';

const RUNTIME_URL = process.env.ELAINA_RUNTIME_URL || 'http://127.0.0.1:11451';
const CONNECTOR_ID = process.env.CONNECTOR_ID || 'qq_bot_elaina_lab';
const PLATFORM = process.env.PLATFORM || 'qq';

// ── Default policy (can be overridden via connector-specific config) ───

function loadPolicy(): ConnectorPolicyConfig {
  const allowedSenders = process.env.ELAINA_QQ_ALLOWED_SENDERS
    ? process.env.ELAINA_QQ_ALLOWED_SENDERS.split(',').map((s) => s.trim()).filter(Boolean)
    : [];

  const allowedConversations = process.env.ELAINA_QQ_ALLOWED_CONVERSATIONS
    ? process.env.ELAINA_QQ_ALLOWED_CONVERSATIONS.split(',').map((s) => s.trim()).filter(Boolean)
    : [];

  const configuredAccessMode = process.env.ELAINA_SOCIAL_ACCESS_MODE || 'observe_only';
  if (configuredAccessMode !== 'observe_only' && configuredAccessMode !== 'command_bridge') {
    throw new Error(
      `Invalid ELAINA_SOCIAL_ACCESS_MODE '${configuredAccessMode}'; expected observe_only or command_bridge`
    );
  }
  const accessMode = configuredAccessMode as SocialAccessMode;

  const explicitOpenAccess =
    allowedSenders.includes('*') || allowedConversations.includes('*');
  if (explicitOpenAccess && process.env.QQ_SANDBOX_MODE !== 'true') {
    throw new Error('Wildcard social allowlists are permitted only when QQ_SANDBOX_MODE=true');
  }

  return {
    connector_id: CONNECTOR_ID,
    platform: PLATFORM,
    enabled: process.env.CONNECTOR_ENABLED !== 'false',
    access_mode: accessMode,
    allowed_senders: allowedSenders,
    allowed_conversations: allowedConversations,
    allowed_commands: ['dialogue', 'coding_start', 'coding_status', 'coding_approve', 'coding_cancel'],
    outbound_policy: 'draft_external_messages',
    memory_policy: 'no_long_term_memory_without_opt_in',
    rate_limits: {
      messages_per_minute: parseInt(process.env.RATE_LIMIT_MSG_PER_MIN || '12', 10),
      coding_commands_per_hour: parseInt(process.env.RATE_LIMIT_CODING_PER_HOUR || '6', 10),
    },
  };
}

// ── Main ───────────────────────────────────────────────────────────────

async function main(): Promise<void> {
  console.log(`[elaina-social-connector] Starting connector '${CONNECTOR_ID}'...`);
  console.log(`[elaina-social-connector] Runtime URL: ${RUNTIME_URL}`);

  const policy = loadPolicy();
  console.log(
    `[elaina-social-connector] Policy: enabled=${policy.enabled}, ` +
    `access_mode=${policy.access_mode}, ` +
    `allowed_senders=${policy.allowed_senders.length}, ` +
    `allowed_conversations=${policy.allowed_conversations.length}`
  );

  // Platform-specific connector
  let connector;

  if (PLATFORM === 'qq') {
    connector = new QQConnector(policy, RUNTIME_URL);
  } else {
    console.error(`[elaina-social-connector] Unsupported platform: ${PLATFORM}`);
    process.exit(1);
  }

  // Graceful shutdown
  const shutdown = async () => {
    console.log(`[elaina-social-connector] Shutting down...`);
    await connector.stop();
    process.exit(0);
  };

  process.on('SIGINT', shutdown);
  process.on('SIGTERM', shutdown);

  await connector.start();
  console.log(`[elaina-social-connector] Connector '${CONNECTOR_ID}' is running`);
}

main().catch((err) => {
  console.error(`[elaina-social-connector] Fatal error:`, err);
  process.exit(1);
});
