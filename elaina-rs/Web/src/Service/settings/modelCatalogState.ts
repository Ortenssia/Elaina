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
export const connectionKey = (config?: ProviderConfig) => config
  ? `${normalizeModelEndpoint(config.base_url)}\n${config.api_key.trim()}${config.api_type && config.api_type !== "openai_chat" ? `\n${config.api_type}` : ""}` : "";

export async function modelCatalogSourceId(config: ProviderConfig): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(connectionKey(config)));
  return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, "0")).join("");
}

export function matchingCatalog(entry: ModelCatalogProvider | undefined, config: ProviderConfig | undefined, identity?: { key: string; id: string }) {
  return config && identity?.key === connectionKey(config) && entry?.source_id === identity.id
    && entry.endpoint === normalizeModelEndpoint(config.base_url) ? entry : undefined;
}
