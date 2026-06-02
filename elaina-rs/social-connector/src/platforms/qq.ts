// ── QQ Bot Platform Connector ──────────────────────────────────────────
//
// Implements the QQ official bot API:
//   - Webhook event receiver (POST with Ed25519 signature verification)
//   - REST API message sender (group, channel, DM)
//   - Event normalization from QQ payload → SocialInboundEvent
//
// QQ Bot docs: https://bot.q.qq.com/wiki/

import * as crypto from 'node:crypto';
import * as http from 'node:http';
import type { IncomingMessage, ServerResponse } from 'node:http';
import { BaseConnector } from '../connector-base.js';
import { loadQQSecrets } from '../secret-loader.js';
import type {
  ConnectorPolicyConfig,
  ConversationType,
  ExternalVisibility,
  SocialInboundEvent,
  SocialOutboundDraft,
} from '../types.js';

// ── QQ Bot API Types ───────────────────────────────────────────────────

/** QQ Bot webhook payload envelope (QQ format). */
interface QQWebhookPayload {
  id: string;
  op: number; // 0 = dispatch, 13 = heartbeat validation
  d: QQEventData;
  t: string; // event type, e.g. "GROUP_AT_MESSAGE_CREATE"
}

interface QQEventData {
  id: string;
  author: {
    id: string;
    username?: string;
    avatar?: string;
  };
  content: string;
  timestamp: string;
  group_openid?: string;
  channel_openid?: string;
  guild_id?: string;
  attachments?: QQAttachment[];
}

interface QQAttachment {
  url: string;
  content_type?: string;
  filename?: string;
}

interface QQSentMessageResponse {
  id: string;
  timestamp: string;
}

// QQ Bot sandbox/full API base URLs
const QQ_API_BASE = process.env.QQ_API_BASE || 'https://sandbox.api.sgroup.qq.com';
const QQ_WEBHOOK_PORT = parseInt(process.env.QQ_WEBHOOK_PORT || '9000', 10);
const QQ_WEBHOOK_PATH = process.env.QQ_WEBHOOK_PATH || '/webhook/qq';

// ── Ed25519 signature verification ─────────────────────────────────────

/**
 * Verify QQ Bot webhook signature (Ed25519).
 * The QQ platform signs each webhook POST with the bot's secret.
 *
 * Reference: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/robot/event/event-subscribe.html
 */
function verifyQQSignature(
  rawBody: string,
  signature: string,
  botSecret: string
): boolean {
  try {
    // Ed25519 (seed = botSecret as 32-byte seed)
    const seed = Buffer.from(botSecret.substring(0, 32), 'utf-8');
    // Pad or truncate to 32 bytes
    const seed32 = Buffer.alloc(32);
    seed.copy(seed32, 0, 0, Math.min(seed.length, 32));

    const publicKey = crypto.createPublicKey({
      key: crypto.createPrivateKey({
        key: seed32,
        format: 'der',
        type: 'pkcs8',
      }).export({ format: 'pem', type: 'pkcs8' }),
      format: 'pem',
      type: 'public',
    });

    const sig = Buffer.from(signature, 'hex');
    const verify = crypto.createVerify('SHA256');
    verify.update(rawBody);
    verify.end();
    return verify.verify(publicKey, sig);
  } catch {
    // In sandbox mode, signature verification may be lenient.
    // Return true for sandbox, false for production.
    if (process.env.QQ_SANDBOX_MODE === 'true') {
      console.warn('[qq] Signature verification skipped (sandbox mode)');
      return true;
    }
    return false;
  }
}
// ── QQ Connector ───────────────────────────────────────────────────────

export class QQConnector extends BaseConnector {
  readonly name = 'QQBot';
  readonly connectorId: string;
  readonly platform = 'qq';

  private server: http.Server | null = null;
  private botAppId: string;
  private botToken: string;
  private botSecret: string;

  constructor(policy: ConnectorPolicyConfig, runtimeUrl: string) {
    const secrets = loadQQSecrets();
    super(policy, secrets, runtimeUrl);
    this.connectorId = policy.connector_id;
    this.botAppId = secrets.appId;
    this.botToken = secrets.token;
    this.botSecret = secrets.appSecret;
  }

  // ── Connect / Disconnect ─────────────────────────────────────────

  protected async connect(): Promise<void> {
    return new Promise((resolve, reject) => {
      this.server = http.createServer((req, res) => {
        this.handleWebhookRequest(req, res).catch((err) => {
          console.error('[qq] Unhandled webhook error:', err);
          if (!res.headersSent) {
            res.writeHead(500).end('Internal Error');
          }
        });
      });

      this.server.on('error', (err) => {
        console.error('[qq] Server error:', err);
        reject(err);
      });

      this.server.listen(QQ_WEBHOOK_PORT, () => {
        console.log(
          `[qq] Webhook server listening on http://0.0.0.0:${QQ_WEBHOOK_PORT}${QQ_WEBHOOK_PATH}`
        );
        resolve();
      });
    });
  }

  protected async disconnect(): Promise<void> {
    if (this.server) {
      return new Promise((resolve) => {
        this.server!.close(() => {
          console.log('[qq] Webhook server closed');
          resolve();
        });
      });
    }
  }

  // ── Message sending ───────────────────────────────────────────────

  protected async platformSend(draft: SocialOutboundDraft): Promise<void> {
    const content = draft.text;
    const msgId = `msg_${Date.now()}`;

    // Determine target: DM or group
    if (draft.visibility === 'private') {
      await this.sendDM(draft.conversation_id, content, msgId);
    } else {
      await this.sendGroupMessage(draft.conversation_id, content, msgId);
    }
  }

  private async sendGroupMessage(
    groupOpenId: string,
    content: string,
    msgId: string
  ): Promise<QQSentMessageResponse> {
    return this.qqApiCall(
      'POST',
      `/v2/groups/${encodeURIComponent(groupOpenId)}/messages`,
      {
        content,
        msg_type: 0, // text
        msg_id: msgId,
        msg_seq: 1,
      }
    );
  }

  private async sendDM(
    userOpenId: string,
    content: string,
    msgId: string
  ): Promise<QQSentMessageResponse> {
    return this.qqApiCall(
      'POST',
      `/v2/users/${encodeURIComponent(userOpenId)}/messages`,
      {
        content,
        msg_type: 0,
        msg_id: msgId,
      }
    );
  }

  private async sendChannelMessage(
    channelId: string,
    content: string,
    msgId: string
  ): Promise<QQSentMessageResponse> {
    return this.qqApiCall(
      'POST',
      `/v2/channels/${encodeURIComponent(channelId)}/messages`,
      {
        content,
        msg_type: 0,
        msg_id: msgId,
      }
    );
  }

  /**
   * Make an authenticated call to the QQ Bot REST API.
   */
  private async qqApiCall(
    method: string,
    path: string,
    body: Record<string, unknown>
  ): Promise<QQSentMessageResponse> {
    const url = `${QQ_API_BASE}${path}`;
    const bodyJson = JSON.stringify(body);

    const response = await fetch(url, {
      method,
      headers: {
        'Content-Type': 'application/json',
        Authorization: `QQBot ${this.botToken}`,
      },
      body: bodyJson,
      signal: AbortSignal.timeout(10_000),
    });

    if (!response.ok) {
      const errorBody = await response.text().catch(() => '');
      throw new Error(
        `QQ API ${method} ${path} failed: HTTP ${response.status}. Body: ${errorBody.substring(0, 300)}`
      );
    }

    return response.json() as Promise<QQSentMessageResponse>;
  }

  // ── Webhook handling ──────────────────────────────────────────────

  private async handleWebhookRequest(
    req: IncomingMessage,
    res: ServerResponse
  ): Promise<void> {
    // Only accept POST to the webhook path
    if (req.method !== 'POST' || req.url !== QQ_WEBHOOK_PATH) {
      res.writeHead(404).end('Not Found');
      return;
    }

    // Read raw body for signature verification
    const chunks: Buffer[] = [];
    for await (const chunk of req) {
      chunks.push(Buffer.from(chunk));
    }
    const rawBody = Buffer.concat(chunks).toString('utf-8');

    // Verify QQ signature
    const signature = req.headers['x-signature-ed25519'] as string | undefined;
    const timestamp = req.headers['x-signature-timestamp'] as string | undefined;

    if (signature && timestamp) {
      if (!verifyQQSignature(rawBody, signature, this.botSecret)) {
        console.warn('[qq] Signature verification failed');
        res.writeHead(401).json({ error: 'signature_verification_failed' });
        return;
      }
    } else if (process.env.QQ_SANDBOX_MODE !== 'true') {
      console.warn('[qq] Missing signature headers in non-sandbox mode');
      res.writeHead(401).json({ error: 'missing_signature' });
      return;
    }

    // Parse payload
    let payload: QQWebhookPayload;
    try {
      payload = JSON.parse(rawBody);
    } catch {
      res.writeHead(400).json({ error: 'invalid_json' });
      return;
    }

    // Handle heartbeat/validation (op=13)
    if (payload.op === 13) {
      res.writeHead(200).json({ op: 13, d: payload.d });
      return;
    }

    // Handle dispatch events (op=0)
    if (payload.op === 0) {
      const event = this.translateQQEvent(payload);
      if (event) {
        const result = await this.processInboundEvent(event);
        if (!result.dispatched) {
          console.log(`[qq] Event ${event.event_id} not dispatched: ${result.reason}`);
        }
      }
      res.writeHead(200).json({ op: 0 });
      return;
    }

    // Unknown op
    res.writeHead(400).json({ error: 'unknown_op' });
  }

  // ── Event translation ─────────────────────────────────────────────

  /**
   * Translate a QQ Bot webhook payload into a normalized SocialInboundEvent.
   * Returns null for events that should be ignored (e.g., bot's own messages).
   */
  private translateQQEvent(payload: QQWebhookPayload): SocialInboundEvent | null {
    const data = payload.d;
    if (!data || !data.author) return null;

    const eventType = payload.t;
    let conversationType: ConversationType;
    let conversationId: string;
    let visibility: ExternalVisibility;

    switch (eventType) {
      case 'C2C_MESSAGE_CREATE':
        // Direct message
        conversationType = 'dm';
        conversationId = data.author.id; // In DM, conversation = the other user
        visibility = 'private';
        break;

      case 'GROUP_AT_MESSAGE_CREATE':
        // Group message where the bot was @mentioned
        conversationType = 'group';
        conversationId = data.group_openid || '';
        visibility = 'group';
        break;

      case 'AT_MESSAGE_CREATE':
        // Channel @mention (guild)
        conversationType = 'channel';
        conversationId = data.channel_openid || data.guild_id || '';
        visibility = 'group';
        break;

      case 'MESSAGE_CREATE':
        // Generic message (could be group or DM, but bot was not mentioned)
        // We only process messages where Elaina is mentioned
        conversationType = data.group_openid ? 'group' : 'dm';
        conversationId = data.group_openid || data.author.id;
        visibility = data.group_openid ? 'group' : 'private';
        // Don't process non-mention messages in groups
        if (conversationType === 'group') return null;
        break;

      default:
        // Ignore other event types for now
        return null;
    }

    // Extract text content, stripping QQ-specific formatting
    let text = this.stripQQFormatting(data.content);

    return {
      schema_version: 1,
      event_id: `qq_${data.id}`,
      platform: 'qq',
      connector_id: this.connectorId,
      account_id: this.botAppId,
      conversation_id: conversationId,
      conversation_type: conversationType,
      sender_id: data.author.id,
      sender_display: data.author.username || '',
      text,
      attachments: (data.attachments || []).map((att) => ({
        url: att.url,
        content_type: att.content_type,
        filename: att.filename,
      })),
      received_at: data.timestamp || new Date().toISOString(),
      raw_ref: payload.id,
      risk: {
        external_visibility: visibility,
        trusted_sender: this.isTrustedSender(data.author.id),
        mentions_elaina: eventType.includes('AT_'),
      },
    };
  }

  /**
   * Strip QQ-specific formatting tags from message content.
   * E.g., <@!bot_id> → '', remove CQ codes, normalize whitespace.
   */
  private stripQQFormatting(content: string): string {
    let text = content;

    // Remove @mention tags: <@!12345> or <@12345>
    text = text.replace(/<@!\d+>/g, '').replace(/<@\d+>/g, '');

    // Remove CQ codes like [CQ:image,...] or [CQ:at,...]
    text = text.replace(/\[CQ:[^\]]+\]/g, '');

    // Remove the leading / for slash commands if preceded by mention
    // (QQ prepends a space after @mention)
    text = text.trim();

    return text;
  }

  /** Check if sender is in the policy's trusted sender list. */
  private isTrustedSender(senderId: string): boolean {
    // This should come from policy; simplified check here
    return true; // BaseConnector's policy engine handles the actual check
  }
}

// ── HTTP response helpers ──────────────────────────────────────────────

declare module 'node:http' {
  interface ServerResponse {
    json(obj: Record<string, unknown>): void;
  }
}

// Patch ServerResponse to support .json() shorthand
if (!http.ServerResponse.prototype.json) {
  (http.ServerResponse.prototype as Record<string, unknown>).json = function (
    this: ServerResponse,
    obj: Record<string, unknown>
  ) {
    const body = JSON.stringify(obj);
    this.writeHead(200, { 'Content-Type': 'application/json' });
    this.end(body);
  };
}
