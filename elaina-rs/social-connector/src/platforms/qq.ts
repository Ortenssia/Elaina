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
 *
 * QQ writes the Ed25519 signature over the raw body + timestamp.
 * The bot's AppSecret is the 32-byte seed for the Ed25519 keypair.
 *
 * In sandbox mode, verification is skipped (QQ sandbox may not enforce it).
 * In production, we need a proper Ed25519 library (e.g., `@noble/ed25519`).
 *
 * Reference: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/robot/event/event-subscribe.html
 */
function verifyQQSignature(
  rawBody: string,
  signatureHex: string,
  timestamp: string,
  botSecret: string
): boolean {
  // Sandbox mode: skip verification
  if (process.env.QQ_SANDBOX_MODE === 'true') {
    return true;
  }

  try {
    // QQ's signature is over: timestamp + rawBody
    const message = timestamp + rawBody;
    const signature = Buffer.from(signatureHex, 'hex');

    // Derive the Ed25519 keypair from the AppSecret seed.
    // The AppSecret should be a 32-byte hex string.
    const seed = Buffer.from(botSecret.substring(0, 64), 'hex');
    if (seed.length < 32) {
      console.error(
        '[qq] AppSecret must be at least 32 bytes (64 hex chars). ' +
        `Got ${seed.length} bytes from first ${botSecret.length} chars.`
      );
      return false;
    }

    // Node.js crypto does not natively support importing raw Ed25519 seeds.
    // For production use, add a dependency on `@noble/ed25519` or equivalent:
    //
    //   import * as ed from '@noble/ed25519';
    //   const publicKey = await ed.getPublicKeyAsync(seed32);
    //   return await ed.verifyAsync(signature, message, publicKey);
    //
    // Until then, this is a stub for production builds.
    console.error(
      '[qq] Ed25519 verification not available without @noble/ed25519. ' +
      'Set QQ_SANDBOX_MODE=true for development.'
    );
    return false;
  } catch (err) {
    console.error('[qq] Signature verification error:', err);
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
      if (!verifyQQSignature(rawBody, signature, timestamp, this.botSecret)) {
        console.warn('[qq] Signature verification failed');
        writeJson(res, 401, { error: 'signature_verification_failed' });
        return;
      }
    } else if (process.env.QQ_SANDBOX_MODE !== 'true') {
      console.warn('[qq] Missing signature headers in non-sandbox mode');
      writeJson(res, 401, { error: 'missing_signature' });
      return;
    }

    // Parse payload
    let payload: QQWebhookPayload;
    try {
      payload = JSON.parse(rawBody);
    } catch {
      writeJson(res, 400, { error: 'invalid_json' });
      return;
    }

    // Handle heartbeat/validation (op=13)
    if (payload.op === 13) {
      writeJson(res, 200, { op: 13, d: payload.d });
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
      writeJson(res, 200, { op: 0 });
      return;
    }

    // Unknown op
    writeJson(res, 400, { error: 'unknown_op' });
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

  /** Check if sender is in the policy's allowed senders list. */
  private isTrustedSender(senderId: string): boolean {
    return this.policyEngine.isSenderAllowed(senderId).allowed;
  }
}

// ── HTTP response helpers ──────────────────────────────────────────────

/** Write a JSON response with the given status code. */
function writeJson(
  res: ServerResponse,
  statusCode: number,
  obj: Record<string, unknown>
): void {
  const body = JSON.stringify(obj);
  res.writeHead(statusCode, { 'Content-Type': 'application/json' });
  res.end(body);
}
