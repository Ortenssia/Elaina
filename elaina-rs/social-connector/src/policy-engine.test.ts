import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import test from 'node:test';

import { BaseConnector } from './connector-base.js';
import { PolicyEngine } from './policy-engine.js';
import type {
  ConnectorPolicyConfig,
  ParsedSocialCommand,
  SocialInboundEvent,
  SocialOutboundDraft,
} from './types.js';

function policy(overrides: Partial<ConnectorPolicyConfig> = {}): ConnectorPolicyConfig {
  return {
    connector_id: 'qq_test',
    platform: 'qq',
    enabled: true,
    access_mode: 'observe_only',
    allowed_senders: ['sender_1'],
    allowed_conversations: ['group_1'],
    allowed_commands: ['dialogue'],
    outbound_policy: 'draft_external_messages',
    memory_policy: 'no_long_term_memory_without_opt_in',
    rate_limits: {
      messages_per_minute: 12,
    },
    ...overrides,
  };
}

function event(): SocialInboundEvent {
  return {
    schema_version: 1,
    event_id: 'event_1',
    platform: 'qq',
    connector_id: 'qq_test',
    account_id: 'bot_1',
    conversation_id: 'group_1',
    conversation_type: 'group',
    sender_id: 'sender_1',
    sender_display: 'sender',
    text: '普通消息',
    attachments: [],
    received_at: new Date().toISOString(),
    risk: {
      external_visibility: 'group',
      trusted_sender: true,
      mentions_elaina: false,
    },
  };
}

function command(): ParsedSocialCommand {
  return {
    event_id: 'event_1',
    platform: 'qq',
    connector_id: 'qq_test',
    conversation_id: 'group_1',
    conversation_type: 'group',
    sender_id: 'sender_1',
    sender_display: 'sender',
    command: 'elaina',
    argument: '早上好',
    received_at: new Date().toISOString(),
  };
}

test('empty allowlists fail closed', () => {
  const engine = new PolicyEngine(policy({
    allowed_senders: [],
    allowed_conversations: [],
  }));

  assert.deepEqual(engine.evaluateInbound(event()), {
    allowed: false,
    reason: 'sender_allowlist_required',
  });
});

test('observe-only mode admits authorized inbox events but denies commands', () => {
  const engine = new PolicyEngine(policy());

  assert.equal(engine.evaluateInbound(event()).allowed, true);
  assert.deepEqual(engine.evaluateCommand(command()), {
    allowed: false,
    reason: 'observe_only_mode',
  });
});

test('command bridge still requires an allowed command category', () => {
  const engine = new PolicyEngine(policy({ access_mode: 'command_bridge' }));

  assert.equal(engine.evaluateInbound(event()).allowed, true);
  assert.equal(engine.evaluateCommand(command()).allowed, true);

  const closed = new PolicyEngine(policy({ access_mode: 'command_bridge', allowed_commands: [] }));
  assert.equal(closed.evaluateCommand(command()).allowed, false);
  const help = command();
  help.command = 'help';
  assert.equal(closed.evaluateCommand(help).allowed, true);
});

class TestConnector extends BaseConnector {
  readonly name = 'test-connector';

  constructor(connectorPolicy: ConnectorPolicyConfig, runtimeUrl: string) {
    super(
      connectorPolicy,
      { appId: 'test-app', appSecret: 'test-secret' },
      runtimeUrl,
      connectorPolicy.connector_id,
      connectorPolicy.platform
    );
  }

  protected async connect(): Promise<void> {}
  protected async disconnect(): Promise<void> {}
  protected async platformSend(_draft: SocialOutboundDraft): Promise<void> {}

  observe(inbound: SocialInboundEvent) {
    return this.processInboundEvent(inbound);
  }
}

test('observe-only connector persists one inbox event and dispatches no command', async (t) => {
  const envelopes: Array<Record<string, unknown>> = [];
  const server = createServer((request, response) => {
    const chunks: Buffer[] = [];
    request.on('data', (chunk) => chunks.push(Buffer.from(chunk)));
    request.on('end', () => {
      envelopes.push(JSON.parse(Buffer.concat(chunks).toString('utf-8')));
      response.writeHead(200, { 'Content-Type': 'application/json' });
      response.end(JSON.stringify({ ok: true }));
    });
  });
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  t.after(() => server.close());

  const address = server.address();
  assert.ok(address && typeof address === 'object');
  const connector = new TestConnector(policy(), `http://127.0.0.1:${address.port}`);
  const inbound = event();
  inbound.text = '/elaina 早上好';

  assert.deepEqual(await connector.observe(inbound), {
    dispatched: false,
    reason: 'observed_to_inbox',
  });
  assert.equal(envelopes.length, 1);
  assert.equal(
    (envelopes[0].payload as Record<string, unknown>).action,
    'ingest_social_event'
  );
});
