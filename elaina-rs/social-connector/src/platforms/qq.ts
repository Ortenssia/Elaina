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
  id?: string;
  author: {
    id: string;
    username?: string;
    avatar?: string;
  };
  content: string;
  timestamp?: string | number;
  group_openid?: string;
  group_id?: string;
  channel_openid?: string;
  channel_id?: string;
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

interface QQAccessTokenResponse {
  access_token?: string;
  accessToken?: string;
  expires_in?: number | string;
  expiresIn?: number | string;
  error?: string;
  message?: string;
}

interface QQGatewayResponse {
  url?: string;
}

interface QQGatewayPayload {
  op: number;
  d?: unknown;
  s?: number;
  t?: string;
}

interface QQGatewayHello {
  heartbeat_interval?: number;
}

interface QQGatewayReady {
  session_id?: string;
  user?: {
    id?: string;
    username?: string;
  };
}

type QQReceiverMode = 'webhook' | 'gateway';

// QQ Bot sandbox/full API base URLs
const QQ_API_BASE = process.env.QQ_API_BASE ||
  (process.env.QQ_SANDBOX_MODE === 'true'
    ? 'https://sandbox.api.sgroup.qq.com'
    : 'https://api.sgroup.qq.com');
const QQ_WEBHOOK_PORT = parseInt(process.env.QQ_WEBHOOK_PORT || '9000', 10);
const QQ_WEBHOOK_PATH = process.env.QQ_WEBHOOK_PATH || '/webhook/qq';
const QQ_APP_ACCESS_TOKEN_URL = process.env.QQ_APP_ACCESS_TOKEN_URL ||
  'https://bots.qq.com/app/getAppAccessToken';
const QQ_GATEWAY_MAX_RECONNECT = parseInt(
  process.env.ELAINA_QQ_GATEWAY_MAX_RECONNECT ||
  process.env.QQ_GATEWAY_MAX_RECONNECT ||
  '10',
  10
);
const QQ_GATEWAY_RECONNECT_BASE_MS = parseInt(
  process.env.ELAINA_QQ_GATEWAY_RECONNECT_BASE_MS ||
  process.env.QQ_GATEWAY_RECONNECT_BASE_MS ||
  '1000',
  10
);

const QQ_INTENT_BITS: Record<string, number> = {
  GUILDS: 1 << 0,
  GUILD_MEMBERS: 1 << 1,
  GUILD_MESSAGES: 1 << 9,
  GUILD_MESSAGE_REACTIONS: 1 << 10,
  DIRECT_MESSAGE: 1 << 12,
  DIRECT_MESSAGE_CREATE: 1 << 12,
  GROUP_AND_C2C_EVENT: 1 << 25,
  C2C_MESSAGE_CREATE: 1 << 25,
  GROUP_AT_MESSAGE_CREATE: 1 << 25,
  INTERACTION: 1 << 26,
  MESSAGE_AUDIT: 1 << 27,
  FORUMS_EVENT: 1 << 28,
  FORUMS: 1 << 28,
  AUDIO_ACTION: 1 << 29,
  PUBLIC_GUILD_MESSAGES: 1 << 30,
  AT_MESSAGES: 1 << 30,
  AT_MESSAGE_CREATE: 1 << 30,
};

function loadReceiverMode(): QQReceiverMode {
  const raw = (
    process.env.ELAINA_QQ_RECEIVER_MODE ||
    process.env.QQ_RECEIVER_MODE ||
    'webhook'
  ).trim().toLowerCase();

  if (raw === 'gateway' || raw === 'websocket' || raw === 'ws') {
    return 'gateway';
  }
  if (raw === 'webhook' || raw === 'http') {
    return 'webhook';
  }

  throw new Error(
    `Unsupported QQ receiver mode '${raw}'. Use 'gateway' or 'webhook'.`
  );
}

function loadGatewayIntents(): number {
  const raw =
    process.env.ELAINA_QQ_GATEWAY_INTENTS ||
    process.env.QQ_GATEWAY_INTENTS ||
    'GROUP_AND_C2C_EVENT,PUBLIC_GUILD_MESSAGES';

  const trimmed = raw.trim();
  if (/^\d+$/.test(trimmed)) {
    return Number(trimmed);
  }

  return trimmed
    .split(/[,\s|]+/)
    .map((item) => item.trim().toUpperCase())
    .filter(Boolean)
    .reduce((mask, name) => {
      const bit = QQ_INTENT_BITS[name];
      if (bit === undefined) {
        throw new Error(`Unknown QQ gateway intent '${name}'.`);
      }
      return mask | bit;
    }, 0);
}

function normalizeTimestamp(timestamp: string | number | undefined): string {
  if (typeof timestamp === 'number') {
    const millis = timestamp > 10_000_000_000 ? timestamp : timestamp * 1000;
    return new Date(millis).toISOString();
  }
  if (typeof timestamp === 'string' && timestamp.trim().length > 0) {
    return timestamp;
  }
  return new Date().toISOString();
}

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

  private server: http.Server | null = null;
  private gatewaySocket: WebSocket | null = null;
  private gatewayHeartbeatInterval: ReturnType<typeof setInterval> | null = null;
  private gatewayReconnectTimer: ReturnType<typeof setTimeout> | null = null;
  private gatewaySequence: number | null = null;
  private gatewaySessionId: string | null = null;
  private gatewayReconnectAttempts = 0;
  private gatewayStopping = false;
  private accessToken: string | null = null;
  private accessTokenExpiresAt = 0;
  private botAppId: string;
  private botToken?: string;
  private botSecret: string;
  private receiverMode: QQReceiverMode;
  private gatewayIntents: number;

  constructor(policy: ConnectorPolicyConfig, runtimeUrl: string) {
    const secrets = loadQQSecrets();
    super(policy, secrets, runtimeUrl, policy.connector_id, 'qq');
    this.botAppId = secrets.appId;
    this.botToken = secrets.token;
    this.botSecret = secrets.appSecret;
    this.receiverMode = loadReceiverMode();
    this.gatewayIntents = loadGatewayIntents();
  }

  // ── Connect / Disconnect ─────────────────────────────────────────

  protected async connect(): Promise<void> {
    if (this.receiverMode === 'gateway') {
      await this.connectGateway();
      return;
    }

    await this.connectWebhook();
  }

  private async connectWebhook(): Promise<void> {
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
    this.gatewayStopping = true;
    if (this.gatewayReconnectTimer) {
      clearTimeout(this.gatewayReconnectTimer);
      this.gatewayReconnectTimer = null;
    }
    if (this.gatewayHeartbeatInterval) {
      clearInterval(this.gatewayHeartbeatInterval);
      this.gatewayHeartbeatInterval = null;
    }
    if (this.gatewaySocket) {
      this.gatewaySocket.close();
      this.gatewaySocket = null;
      console.log('[qq] Gateway socket closed');
    }

    if (this.server) {
      return new Promise((resolve) => {
        this.server!.close(() => {
          console.log('[qq] Webhook server closed');
          resolve();
        });
      });
    }
  }

  // ── Gateway/WebSocket handling ───────────────────────────────────

  private async connectGateway(): Promise<void> {
    this.gatewayStopping = false;
    const gatewayUrl = await this.getGatewayUrl();

    await new Promise<void>((resolve, reject) => {
      let settled = false;
      const startupTimer = setTimeout(() => {
        if (!settled) {
          settled = true;
          reject(new Error('QQ gateway connection timed out'));
        }
      }, 30_000);

      const socket = new WebSocket(gatewayUrl);
      this.gatewaySocket = socket;

      socket.addEventListener('open', () => {
        if (!settled) {
          settled = true;
          clearTimeout(startupTimer);
          this.gatewayReconnectAttempts = 0;
          console.log(
            `[qq] Gateway socket connected; waiting for Hello/READY with intents=${this.gatewayIntents}`
          );
          resolve();
        }
      });

      socket.addEventListener('message', (event) => {
        this.handleGatewayMessage(event.data).catch((err) => {
          this.health.setError(`Gateway message failed: ${(err as Error).message}`);
          console.warn(`[qq] Gateway message failed: ${(err as Error).message}`);
        });
      });

      socket.addEventListener('close', (event) => {
        clearTimeout(startupTimer);
        this.gatewaySocket = null;
        this.clearGatewayHeartbeat();
        console.warn(`[qq] Gateway socket closed: code=${event.code} reason=${event.reason}`);
        if (!settled) {
          settled = true;
          reject(new Error(`QQ gateway closed before startup: ${event.code}`));
        }
        this.scheduleGatewayReconnect();
      });

      socket.addEventListener('error', () => {
        this.health.setError('QQ gateway socket error');
        if (!settled) {
          settled = true;
          clearTimeout(startupTimer);
          reject(new Error('QQ gateway socket error'));
        }
      });
    });
  }

  private async handleGatewayMessage(data: unknown): Promise<void> {
    const text = await this.decodeGatewayMessage(data);
    const payload = JSON.parse(text) as QQGatewayPayload;

    if (typeof payload.s === 'number') {
      this.gatewaySequence = payload.s;
    }

    switch (payload.op) {
      case 10:
        this.startGatewayHeartbeat(payload.d as QQGatewayHello);
        await this.sendGatewayIdentify();
        break;

      case 0:
        await this.handleGatewayDispatch(payload);
        break;

      case 7:
        console.warn('[qq] Gateway requested reconnect');
        this.reconnectGatewayNow();
        break;

      case 9:
        this.gatewaySessionId = null;
        console.warn('[qq] Gateway reported invalid session; reconnecting');
        this.reconnectGatewayNow();
        break;

      case 11:
        // Heartbeat ACK.
        break;

      default:
        console.log(`[qq] Ignoring gateway opcode ${payload.op}`);
    }
  }

  private async handleGatewayDispatch(payload: QQGatewayPayload): Promise<void> {
    const eventType = payload.t;
    if (!eventType) return;

    if (eventType === 'READY') {
      const ready = payload.d as QQGatewayReady;
      this.gatewaySessionId = ready.session_id || null;
      this.health.setError(null);
      console.log(
        `[qq] Gateway READY for bot ${ready.user?.username || ready.user?.id || this.botAppId}`
      );
      return;
    }

    const event = this.translateQQEvent({
      id: `${eventType}:${this.gatewaySequence ?? Date.now()}`,
      op: 0,
      t: eventType,
      d: payload.d as QQEventData,
    });

    if (event) {
      const result = await this.processInboundEvent(event);
      if (!result.dispatched) {
        console.log(`[qq] Event ${event.event_id} not dispatched: ${result.reason}`);
      }
    }
  }

  private async decodeGatewayMessage(data: unknown): Promise<string> {
    if (typeof data === 'string') {
      return data;
    }
    if (data instanceof ArrayBuffer) {
      return Buffer.from(data).toString('utf-8');
    }
    if (ArrayBuffer.isView(data)) {
      return Buffer.from(data.buffer, data.byteOffset, data.byteLength).toString('utf-8');
    }
    if (data instanceof Blob) {
      return data.text();
    }
    return String(data);
  }

  private startGatewayHeartbeat(hello: QQGatewayHello): void {
    this.clearGatewayHeartbeat();
    const intervalMs = hello.heartbeat_interval || 41_250;
    this.gatewayHeartbeatInterval = setInterval(() => {
      this.sendGatewayPayload({
        op: 1,
        d: this.gatewaySequence,
      });
    }, intervalMs);
  }

  private clearGatewayHeartbeat(): void {
    if (this.gatewayHeartbeatInterval) {
      clearInterval(this.gatewayHeartbeatInterval);
      this.gatewayHeartbeatInterval = null;
    }
  }

  private async sendGatewayIdentify(): Promise<void> {
    const token = await this.getAccessToken();
    this.sendGatewayPayload({
      op: 2,
      d: {
        token: `QQBot ${token}`,
        intents: this.gatewayIntents,
        shard: [0, 1],
        properties: {
          os: process.platform,
          browser: 'elaina-social-connector',
          device: 'elaina-social-connector',
        },
      },
    });
  }

  private sendGatewayPayload(payload: Record<string, unknown>): void {
    if (!this.gatewaySocket || this.gatewaySocket.readyState !== WebSocket.OPEN) {
      return;
    }
    this.gatewaySocket.send(JSON.stringify(payload));
  }

  private reconnectGatewayNow(): void {
    if (this.gatewaySocket) {
      this.gatewaySocket.close();
      return;
    }
    this.scheduleGatewayReconnect();
  }

  private scheduleGatewayReconnect(): void {
    if (this.gatewayStopping || this.receiverMode !== 'gateway') {
      return;
    }
    if (this.gatewayReconnectTimer) {
      return;
    }
    if (this.gatewayReconnectAttempts >= QQ_GATEWAY_MAX_RECONNECT) {
      this.health.setError('QQ gateway reconnect limit reached');
      console.warn('[qq] Gateway reconnect limit reached');
      return;
    }

    const delayMs = Math.min(
      QQ_GATEWAY_RECONNECT_BASE_MS * 2 ** this.gatewayReconnectAttempts,
      30_000
    );
    this.gatewayReconnectAttempts++;
    this.gatewayReconnectTimer = setTimeout(() => {
      this.gatewayReconnectTimer = null;
      this.connectGateway().catch((err) => {
        this.health.setError(`Gateway reconnect failed: ${(err as Error).message}`);
        console.warn(`[qq] Gateway reconnect failed: ${(err as Error).message}`);
        this.scheduleGatewayReconnect();
      });
    }, delayMs);
  }

  private async getAccessToken(): Promise<string> {
    const now = Date.now();
    if (this.accessToken && now < this.accessTokenExpiresAt - 60_000) {
      return this.accessToken;
    }

    const response = await fetch(QQ_APP_ACCESS_TOKEN_URL, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        appId: this.botAppId,
        clientSecret: this.botSecret,
      }),
      signal: AbortSignal.timeout(10_000),
    });

    if (!response.ok) {
      const body = await response.text().catch(() => '');
      throw new Error(
        `QQ access token failed: HTTP ${response.status}. Body: ${body.substring(0, 200)}`
      );
    }

    const data = await response.json() as QQAccessTokenResponse;
    const token = data.access_token || data.accessToken;
    if (!token) {
      throw new Error(`QQ access token response missing token: ${data.error || data.message || 'unknown'}`);
    }

    const expiresIn = Number(data.expires_in || data.expiresIn || 1800);
    this.accessToken = token;
    this.accessTokenExpiresAt = now + Math.max(expiresIn - 60, 60) * 1000;
    return token;
  }

  private async getGatewayUrl(): Promise<string> {
    const token = await this.getAccessToken();
    const response = await fetch(`${QQ_API_BASE}/gateway`, {
      method: 'GET',
      headers: {
        Authorization: `QQBot ${token}`,
      },
      signal: AbortSignal.timeout(10_000),
    });

    if (!response.ok) {
      const body = await response.text().catch(() => '');
      throw new Error(
        `QQ gateway discovery failed: HTTP ${response.status}. Body: ${body.substring(0, 200)}`
      );
    }

    const data = await response.json() as QQGatewayResponse;
    if (!data.url) {
      throw new Error('QQ gateway discovery response missing url');
    }
    return data.url;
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
    const accessToken = await this.getAccessToken();

    const response = await fetch(url, {
      method,
      headers: {
        'Content-Type': 'application/json',
        Authorization: `QQBot ${accessToken}`,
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
        conversationId = data.group_openid || data.group_id || '';
        visibility = 'group';
        break;

      case 'DIRECT_MESSAGE_CREATE':
        // Guild/channel direct message.
        conversationType = 'dm';
        conversationId = data.guild_id || data.author.id;
        visibility = 'private';
        break;

      case 'AT_MESSAGE_CREATE':
        // Channel @mention (guild)
        conversationType = 'channel';
        conversationId = data.channel_openid || data.channel_id || data.guild_id || '';
        visibility = 'group';
        break;

      case 'MESSAGE_CREATE':
        // Generic message (could be group or DM, but bot was not mentioned)
        // We only process messages where Elaina is mentioned
        conversationType = data.group_openid || data.group_id ? 'group' : 'dm';
        conversationId = data.group_openid || data.group_id || data.author.id;
        visibility = data.group_openid || data.group_id ? 'group' : 'private';
        // Don't process non-mention messages in groups
        if (conversationType === 'group') return null;
        break;

      default:
        // Ignore other event types for now
        return null;
    }

    // Extract text content, stripping QQ-specific formatting
    let text = this.stripQQFormatting(data.content || '');

    return {
      schema_version: 1,
      event_id: `qq_${data.id || payload.id}`,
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
      received_at: normalizeTimestamp(data.timestamp),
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
