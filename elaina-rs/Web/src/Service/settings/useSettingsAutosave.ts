import { useCallback, useEffect, useRef, useState } from "react";
import { commandBus } from "../commandBus";
import type { RuntimeConfig } from "../tts";
import { SettingsAutosave, type SettingsSaveState } from "./settingsAutosave";

export function useSettingsAutosave(config: RuntimeConfig | null, enabled: boolean) {
  const [state, setState] = useState<SettingsSaveState>({ phase: "loading", message: "正在读取设置…" });
  const mountedRef = useRef(true);
  const latest = useRef(config);
  latest.current = config;
  const writer = useRef<SettingsAutosave | null>(null);
  if (!writer.current) {
    writer.current = new SettingsAutosave({
      read: commandBus.getRuntimeConfig,
      write: commandBus.saveRuntimeConfig,
      status: (nextState) => {
        if (mountedRef.current) setState(nextState);
      },
    });
  }
  useEffect(() => {
    if (config) writer.current!.observe(config, enabled);
  }, [config, enabled]);
  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      const instance = writer.current;
      if (!instance) return;
      instance.cancelTimer();
      if (latest.current) {
        instance.observe(latest.current, false);
      }
      void instance.flush();
    };
  }, []);
  const flush = useCallback(async (next?: RuntimeConfig) => {
    const current = next ?? latest.current;
    if (current) writer.current!.observe(current, false);
    return writer.current!.flush();
  }, []);
  return { state, flush };
}
