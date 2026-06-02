// ── Secret Loader ──────────────────────────────────────────────────────
// Loads platform credentials from environment variables (with optional
// OS keychain support in the future). Secrets are loaded once at startup
// and never serialized to logs, JSON, or outbound messages.

export interface PlatformSecrets {
  /** QQ bot AppID */
  appId: string;
  /** QQ bot Token (for websocket/webhook auth) */
  token: string;
  /** QQ bot AppSecret (for API signing) */
  appSecret: string;
}

/** Prefix for environment variable names, e.g. "ELAINSA_QQ" */
const ENV_PREFIX = 'ELAINSA_QQ';

/**
 * Load QQ Bot secrets from environment variables.
 *
 * Expected env vars:
 *   ELAINSA_QQ_APP_ID      — Bot AppID
 *   ELAINSA_QQ_TOKEN        — Bot Token
 *   ELAINSA_QQ_APP_SECRET   — Bot AppSecret
 *
 * Throws if any required variable is missing.
 */
export function loadQQSecrets(): PlatformSecrets {
  const appId = requireEnv('ELAINSA_QQ_APP_ID');
  const token = requireEnv('ELAINSA_QQ_TOKEN');
  const appSecret = requireEnv('ELAINSA_QQ_APP_SECRET');

  // Basic validation: non-empty, no placeholder values
  for (const [key, val] of Object.entries({ appId, token, appSecret })) {
    if (val.trim().length === 0) {
      throw new Error(`Secret ${ENV_PREFIX}_${key.toUpperCase()} is empty`);
    }
    if (val.startsWith('your-') || val === 'changeme' || val === 'PLACEHOLDER') {
      throw new Error(
        `Secret ${ENV_PREFIX}_${key.toUpperCase()} appears to be a placeholder. ` +
        `Set real values before starting the connector.`
      );
    }
  }

  return { appId, token, appSecret };
}

/**
 * Redact secrets from a string for safe logging.
 * Replaces known secret values with '[REDACTED]'.
 */
export function redactSecrets(text: string, secrets: PlatformSecrets): string {
  let result = text;
  const toRedact = [secrets.appId, secrets.token, secrets.appSecret];
  for (const secret of toRedact) {
    if (secret && secret.length > 4) {
      // Replace all but first/last 2 chars with REDACTED
      const visible = secret.length > 8 ? 4 : 2;
      const pattern = secret.substring(visible, secret.length - visible);
      result = result.split(pattern).join('[REDACTED]');
    }
  }
  return result;
}

function requireEnv(name: string): string {
  const value = process.env[name];
  if (value === undefined) {
    throw new Error(
      `Missing required environment variable: ${name}. ` +
      `Set it before starting the social connector sidecar.`
    );
  }
  return value;
}
