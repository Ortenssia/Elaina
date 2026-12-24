import type { ModelCatalogProvider } from "../commandBus";
import type { ProviderConfig } from "../tts";

export function normalizeModelEndpoint(baseUrl: string): string {
  try {
    const url = new URL(baseUrl.trim());
    if (!["http:", "https:"].includes(url.protocol) || !url.hostname || url.username || url.password || url.search || url.hash) return "";
    return url.href.replace(/\/+$/, "");
  } catch { return ""; }
}

// This key lives only in memory; never log or persist it.
export const primaryProviderApiKey = (config?: ProviderConfig): string => {
  if (!config) return "";
  const primary = config.api_key?.trim() ?? "";
  if (primary) return primary;
  const extras = Array.isArray(config.api_keys) ? config.api_keys : [];
  return extras.map((k) => k.trim()).find(Boolean) ?? "";
};

export const connectionKey = (config?: ProviderConfig) => config
  ? `${normalizeModelEndpoint(config.base_url)}\n${primaryProviderApiKey(config)}${config.api_type && config.api_type !== "openai_chat" ? `\n${config.api_type}` : ""}` : "";

export async function modelCatalogSourceId(config: ProviderConfig): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(connectionKey(config)));
  return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, "0")).join("");
}

export function matchingCatalog(entry: ModelCatalogProvider | undefined, config: ProviderConfig | undefined, identity?: { key: string; id: string }) {
  return config && identity?.key === connectionKey(config) && entry?.source_id === identity.id
    && entry.endpoint === normalizeModelEndpoint(config.base_url) ? entry : undefined;
}

/**
 * Normalize a provider's optional `enabled_models` allowlist.
 * Empty array means "all discovered models enabled" (backward-compatible default).
 */
export function normalizedEnabledModelSet(config?: Pick<ProviderConfig, "enabled_models"> | null): Set<string> | null {
  const raw = config?.enabled_models;
  if (!Array.isArray(raw) || raw.length === 0) return null;
  const cleaned = raw.map((id) => id.trim()).filter(Boolean);
  return cleaned.length > 0 ? new Set(cleaned) : null;
}

/**
 * Filter a provider's model list by its `enabled_models` allowlist when configured.
 * Any model listed in `alwaysKeepIds` (e.g. an already-bound active route) is preserved.
 */
export function filterEnabledProviderModels<T extends { id: string }>(
  models: T[],
  config?: Pick<ProviderConfig, "enabled_models"> | null,
  alwaysKeepIds?: Iterable<string | null | undefined>,
): T[] {
  const allowed = normalizedEnabledModelSet(config);
  if (!allowed) return models;
  const keep = new Set<string>();
  if (alwaysKeepIds) {
    for (const id of alwaysKeepIds) {
      const t = id?.trim();
      if (t) keep.add(t);
    }
  }
  return models.filter((m) => allowed.has(m.id.trim()) || keep.has(m.id.trim()));
}
