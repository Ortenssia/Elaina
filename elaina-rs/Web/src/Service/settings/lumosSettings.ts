import { useState } from "react";
import {
  commandBus,
  type EnvironmentStateSnapshot,
  type InternalMonologueSnapshot,
  type LifeIntentSnapshot,
  type LifeNarrativeSnapshot,
  type LifeStateSnapshot,
} from "../commandBus";
import type { NoticeFn } from "./settingsControllerTypes";

interface UseLumosSettingsParams {
  showSystemNotice: NoticeFn;
}

export function useLumosSettings({
  showSystemNotice,
}: UseLumosSettingsParams) {
  const [lifeState, setLifeState] = useState<LifeStateSnapshot | null>(null);
  const [lifeNarrative, setLifeNarrative] = useState<LifeNarrativeSnapshot | null>(null);
  const [environmentState, setEnvironmentState] = useState<EnvironmentStateSnapshot | null>(null);
  const [lifeIntents, setLifeIntents] = useState<LifeIntentSnapshot | null>(null);
  const [internalMonologue, setInternalMonologue] = useState<InternalMonologueSnapshot | null>(null);

  const load = async () => {
    const [lifeData, narrativeData, envData, intentData, monologueData] = await Promise.all([
      commandBus.getLifeState(),
      commandBus.getLifeNarrative(),
      commandBus.getEnvironmentAwareness(),
      commandBus.getLifeIntents(12),
      commandBus.getInternalMonologue(12),
    ]);
    setLifeState(lifeData);
    setLifeNarrative(narrativeData);
    setEnvironmentState(envData);
    setLifeIntents(intentData);
    setInternalMonologue(monologueData);
  };

  const handleSetEnvironmentPermission = async (granted: boolean) => {
    try {
      const updated = await commandBus.setEnvironmentPermission(granted);
      setEnvironmentState(updated);
      showSystemNotice(`已${granted ? "开启" : "关闭"}环境感知权限。`, 3000);
    } catch (err) {
      showSystemNotice(`更新环境感知权限失败: ${err}`, 5000);
    }
  };

  return {
    lifeState,
    lifeNarrative,
    environmentState,
    lifeIntents,
    internalMonologue,
    setEnvironmentState,
    load,
    handleSetEnvironmentPermission,
  };
}
