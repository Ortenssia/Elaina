// ── Secret Loader ──────────────────────────────────────────────────────
// Loads platform credentials from environment variables (with optional
// OS keychain support in the future). Secrets are loaded once at startup
// and never serialized to logs, JSON, or outbound messages.

export interface PlatformSecrets {
  /** QQ bot AppID */
  appId: string;
  /** Legacy QQ bot Token, if the platform page still exposes one. */
  token?: string;
  /** QQ bot AppSecret/clientSecret, used to mint app access tokens. */
  appSecret: string;
}

/** Prefix for environment variable names, e.g. "ELAINA_QQ" */
const ENV_PREFIX = 'ELAINA_QQ';

/**
 * Load QQ Bot secrets from environment variables.
 *
 * Expected env vars:
 *   ELAINA_QQ_APP_ID      — Bot AppID
 *   ELAINA_QQ_APP_SECRET  — Bot AppSecret
 *
 * Optional legacy env var:
 *   ELAINA_QQ_TOKEN       — Bot Token, retained for older console surfaces
 *
 * Throws if any required variable is missing.
 */
export function loadQQSecrets(): PlatformSecrets {
  const appId = requireEnv('ELAINA_QQ_APP_ID');
  const token = process.env.ELAINA_QQ_TOKEN?.trim() || undefined;
  const appSecret = requireEnv('ELAINA_QQ_APP_SECRET');

  // Basic validation: non-empty, no placeholder values
  for (const [key, val] of Object.entries({ appId, appSecret })) {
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
  if (token && (token.startsWith('your-') || token === 'changeme' || token === 'PLACEHOLDER')) {
    throw new Error(
      `Secret ${ENV_PREFIX}_TOKEN appears to be a placeholder. ` +
      `Set a real value or remove it before starting the connector.`
    );
  }

  return { appId, token, appSecret };
}

/**
 * Redact secrets from a string for safe logging.
 * Replaces known secret values with '[REDACTED]'.
 */
export function redactSecrets(text: string, secrets: PlatformSecrets): string {
  let result = text;
  const toRedact = [secrets.appId, secrets.token, secrets.appSecret].filter(Boolean);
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
