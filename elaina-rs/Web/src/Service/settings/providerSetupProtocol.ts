import { listen, emitTo, type UnlistenFn } from "@tauri-apps/api/event";
import type { ProviderConfig } from "../tts";
import { PROVIDER_API_TYPES } from "./providerApiTypes";
import { MAX_BUDGET_INTEGER } from "./budgetSettings";

export const providerSetupEvents = {
  ready: "provider-setup-ready",
  context: "provider-setup-context",
  submit: "provider-setup-submit",
  result: "provider-setup-result",
} as const;

export interface ProviderSetupContext {
  session: string;
  names: string[];
  requestLimit?: number | null;
}
export interface ProviderSubmission {
  session: string;
  request: string;
  name: string;
  config: ProviderConfig;
}
export interface ProviderSetupResult {
  request: string;
  error?: string;
  retryable?: boolean;
}

export const newProviderConfig = (): ProviderConfig => ({
  api_type: "openai_chat", base_url: "", api_key: "", timeout_seconds: 120, max_tokens: 4096, temperature: 0.7,
});

export function providerDraftError(name: string, config: ProviderConfig, context: ProviderSetupContext): string | undefined {
  if (!name.trim()) return "请填写供应商名称。";
  if (context.names.includes(name.trim())) return "该供应商名称已存在，请换一个名称。";
  if (!PROVIDER_API_TYPES.some((entry) => entry.value === (config.api_type ?? "openai_chat"))) return "请选择支持的接口类型。";
  try {
    const url = new URL(config.base_url.trim());
    if (!["http:", "https:"].includes(url.protocol) || !url.hostname || url.username || url.password || url.search || url.hash) throw new Error();
  } catch { return "请填写有效的 HTTP 或 HTTPS 接口地址，密钥请放在单独的输入框中。"; }
  for (const [value, label] of [[config.max_tokens, "最大输出"], [config.timeout_seconds, "等待时间"]] as const) {
    if (!Number.isInteger(value) || value < 1 || value > MAX_BUDGET_INTEGER) return `${label}须为大于 0 的整数。`;
  }
  if (!Number.isFinite(config.temperature) || config.temperature < 0 || config.temperature > 2) return "采样温度须在 0～2 之间。";
}

// Explicit labels keep credentials confined to Settings host ("main" or "settings")
// and the transient "provider_setup" child window.
export const sendProviderSetup = async (
  target: "settings" | "provider_setup",
  event: string,
  payload: unknown,
) => {
  if (target === "settings") {
    await Promise.allSettled([
      emitTo("settings", event, payload),
      emitTo("main", event, payload),
    ]);
    return;
  }
  await emitTo(target, event, payload);
};
export async function listenProviderSetup<T>(
  target: "main" | "settings" | "provider_setup",
  event: string,
  handler: (payload: T) => void,
): Promise<UnlistenFn> {
  const cleanup = await listen<T>(event, (event) => handler(event.payload), { target });
  let stopped = false;
  return () => {
    if (stopped) return;
    stopped = true;
    // Tauri listener setup may finish after React StrictMode disposal.
    window.setTimeout(() => { void Promise.resolve(cleanup()).catch(() => {}); }, 0);
  };
}
