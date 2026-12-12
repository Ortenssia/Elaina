import { useEffect, useRef } from "react";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { commandBus } from "../commandBus";
import { MANAGED_WINDOWS } from "../managedWindows";
import type { RuntimeConfig } from "../tts";
import type { NoticeFn, RuntimeConfigSetter } from "./settingsControllerTypes";
import { listenProviderSetup, sendProviderSetup, providerDraftError, providerSetupEvents as events,
  type ProviderSubmission, type ProviderSetupResult } from "./providerSetupProtocol";

function resolveProviderSetupHostTarget(): "main" | "settings" {
  try {
    return getCurrentWebviewWindow().label === "main" ? "main" : "settings";
  } catch {
    return "settings";
  }
}
export function useProviderSetup(config: RuntimeConfig | null, setConfig: RuntimeConfigSetter, notice: NoticeFn, persist: (next: RuntimeConfig) => Promise<boolean>) {
  const latest = useRef({ config, setConfig, notice, persist });
  latest.current = { config, setConfig, notice, persist };
  const registration = useRef<Promise<void> | null>(null);
  const cleanup = useRef<(() => void)[]>([]);
  const generation = useRef(0);
  const activeSession = useRef("");
  const lastResult = useRef<ProviderSetupResult | null>(null);
  const acceptedRequest = useRef("");
  const pendingWrite = useRef<{ request: string; task: Promise<ProviderSetupResult> } | null>(null);

  useEffect(() => () => {
    generation.current++;
    cleanup.current.splice(0).forEach((stop) => stop());
    if (registration.current) void commandBus.closeWindow("provider_setup").catch(() => {});
    registration.current = null;
  }, []);

  return async () => {
    if (!latest.current.config) return;
    try {
      if (!registration.current) {
        const epoch = generation.current;
        registration.current = (async () => {
          const hostTarget = resolveProviderSetupHostTarget();
          const register = async <T,>(event: string, callback: (payload: T) => void) => {
            const stop = await listenProviderSetup(hostTarget, event, callback);
            if (epoch !== generation.current) { stop(); throw new Error("设置页已关闭"); }
            cleanup.current.push(stop);
          };
          await register<{ session: string }>(events.ready, ({ session }) => {
            activeSession.current = session;
            const draft = latest.current.config;
            void sendProviderSetup("provider_setup", events.context, {
              session, names: Object.keys(draft?.providers ?? {}), requestLimit: draft?.memory?.requestContextWindowTokens,
            }).catch(() => latest.current.notice("无法连接供应商配置窗口，请关闭后重试。", 5000));
          });
          await register<ProviderSubmission>(events.submit, (submission) => {
            const apply = async (): Promise<ProviderSetupResult> => {
              const { request, session, config: provider } = submission;
              if (lastResult.current?.request === request) return lastResult.current;
              const current = latest.current.config;
              if (!current || session !== activeSession.current) return { request, error: "设置页已变化，请关闭配置窗口后重新打开。" };
              const name = submission.name.trim();
              let next = current;
              if (acceptedRequest.current !== request) {
                const error = providerDraftError(name, provider, { session, names: Object.keys(current.providers), requestLimit: current.memory?.requestContextWindowTokens });
                if (error) return { request, error };
                next = { ...current, providers: { ...current.providers, [name]: { ...provider, base_url: provider.base_url.trim(), api_key: provider.api_key.trim() } } };
                acceptedRequest.current = request;
                latest.current.config = next;
                latest.current.setConfig(next);
              }
              const saved = await latest.current.persist(next);
              if (!saved) return { request, error: "自动保存未完成，请检查设定书底部的状态后重试确认。", retryable: true };
              const result = { request };
              lastResult.current = result;
              latest.current.notice(`已添加并保存「${name}」。`, 4000);
              return result;
            };
            const active = pendingWrite.current;
            const task = active
              ? active.request === submission.request ? active.task : Promise.resolve({ request: submission.request, error: "仍在保存上一项配置，请稍后重试。", retryable: true })
              : apply();
            if (!active) pendingWrite.current = { request: submission.request, task };
            void task.then((result) => sendProviderSetup("provider_setup", events.result, result))
              .catch(() => latest.current.notice("子窗口未收到保存确认，可重试确认。", 5000))
              .finally(() => { if (pendingWrite.current?.task === task) pendingWrite.current = null; });
          });
        })().catch((error) => {
          cleanup.current.splice(0).forEach((stop) => stop());
          registration.current = null;
          throw error;
        });
      }
      const epoch = generation.current;
      await registration.current;
      if (epoch !== generation.current) return;
      await commandBus.openWindow(MANAGED_WINDOWS.provider_setup);
      if (epoch !== generation.current) await commandBus.closeWindow("provider_setup");
    } catch {
      latest.current.notice("无法打开供应商配置窗口，请重试。", 5000);
    }
  };
}
