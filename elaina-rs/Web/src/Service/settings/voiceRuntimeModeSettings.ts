import { useCallback, useRef, useState } from "react";
import { commandBus } from "../commandBus";
import type { VoiceRuntimeMode, VoiceRuntimeModeStatus } from "../tts";
import type { NoticeFn } from "./settingsControllerTypes";
import type { VoiceRuntimeModeSection } from "./settingsSectionTypes";

export function useVoiceRuntimeModeSettings(showNotice: NoticeFn): VoiceRuntimeModeSection {
  const [status, setStatus] = useState<VoiceRuntimeModeStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const pending = useRef(new Map<string, Promise<VoiceRuntimeModeStatus>>());
  const latest = useRef(0);

  const run = useCallback(async (service: string, operation: () => Promise<VoiceRuntimeModeStatus>, notice?: string) => {
    const operationResult = pending.current.get(service) ?? Promise.resolve().then(operation);
    pending.current.set(service, operationResult);
    const request = ++latest.current;
    setBusy(true);
    setStatus(null);
    setError(null);
    try {
      const result = await operationResult;
      if (request === latest.current) {
        setStatus(result);
        if (notice) showNotice(notice, 5000);
      }
    } catch (cause) {
      if (request === latest.current) setError(String(cause));
    } finally {
      if (pending.current.get(service) === operationResult) pending.current.delete(service);
      if (request === latest.current) setBusy(false);
    }
  }, [showNotice]);

  const refresh = useCallback((service: string) => run(service, () => commandBus.getVoiceRuntimeMode(service)), [run]);
  const save = useCallback((mode: VoiceRuntimeMode, service: string) => run(service,
    () => commandBus.setVoiceRuntimeMode(mode, service),
    "语音运行模式已保存，下次启动语音服务时生效。",
  ), [run]);
  const restart = useCallback((service: string) => run(service, async () => {
    const before = await commandBus.getVoiceRuntimeMode(service);
    if (!before.restart_available) throw new Error("请通过语音服务原来的启动方式重启；当前服务不由应用管理。");
    await commandBus.restartTtsService(service);
    const deadline = Date.now() + 90_000;
    while (Date.now() < deadline) {
      const current = await commandBus.getVoiceRuntimeMode(service);
      if (current.online && current.running_mode === current.policy?.effective_mode) return current;
      await new Promise((resolve) => window.setTimeout(resolve, 1500));
    }
    throw new Error("设置已保存，但语音服务尚未就绪。请稍后刷新状态或检查服务日志。");
  }, "语音服务已重启，运行模式已更新。"), [run]);

  return { status, busy, error, refresh, save, restart };
}
