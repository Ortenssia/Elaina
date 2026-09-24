import { useCallback, useRef, useState } from "react";
import { commandBus } from "../commandBus";
import type { VoiceRuntimeMode, VoiceRuntimeModeStatus } from "../tts";
import type { NoticeFn } from "./settingsControllerTypes";
import type { VoiceRuntimeModeSection } from "./settingsSectionTypes";

export function useVoiceRuntimeModeSettings(showNotice: NoticeFn): VoiceRuntimeModeSection {
  const [status, setStatus] = useState<VoiceRuntimeModeStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const pending = useRef(false);

  const run = useCallback(async (operation: () => Promise<VoiceRuntimeModeStatus>, notice?: string) => {
    if (pending.current) return;
    pending.current = true;
    setBusy(true);
    setError(null);
    try {
      setStatus(await operation());
      if (notice) showNotice(notice, 5000);
    } catch (cause) {
      setError(String(cause));
    } finally {
      pending.current = false;
      setBusy(false);
    }
  }, [showNotice]);

  const refresh = useCallback(() => run(commandBus.getVoiceRuntimeMode), [run]);
  const save = useCallback((mode: VoiceRuntimeMode) => run(
    () => commandBus.setVoiceRuntimeMode(mode),
    "语音运行模式已保存，下次启动语音服务时生效。",
  ), [run]);
  const restart = useCallback(() => run(async () => {
    const before = await commandBus.getVoiceRuntimeMode();
    if (!before.restart_available) throw new Error("请通过语音服务原来的启动方式重启；当前服务不由应用管理。");
    await commandBus.restartTtsService("style-bert-vits2-jpextra");
    const deadline = Date.now() + 90_000;
    while (Date.now() < deadline) {
      const current = await commandBus.getVoiceRuntimeMode();
      setStatus(current);
      if (current.online && current.running_mode === current.policy?.effective_mode) return current;
      await new Promise((resolve) => window.setTimeout(resolve, 1500));
    }
    throw new Error("设置已保存，但语音服务尚未就绪。请稍后刷新状态或检查服务日志。");
  }, "语音服务已重启，运行模式已更新。"), [run]);

  return { status, busy, error, refresh, save, restart };
}
