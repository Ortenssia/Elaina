import { commandBus } from "../commandBus";
import { rebindProviderRoutes } from "./modelRoutePolicy";
import type { ProviderConfig, RuntimeConfig } from "../tts";
import type { NoticeFn, RuntimeConfigSetter } from "./settingsControllerTypes";

interface UseProviderSettingsParams {
  runtimeConfig: RuntimeConfig | null;
  setRuntimeConfig: RuntimeConfigSetter;
  showSystemNotice: NoticeFn;
  onCatalogChanged: () => Promise<void>;
  confirmAction: (message: string, options?: { confirmLabel?: string; danger?: boolean }) => Promise<boolean>;
}

export function useProviderSettings({
  runtimeConfig,
  setRuntimeConfig,
  showSystemNotice,
  onCatalogChanged,
  confirmAction,
}: UseProviderSettingsParams) {
  const updateProvider = (name: string, patch: Partial<ProviderConfig>) => {
    setRuntimeConfig((current) =>
      current
        ? {
            ...current,
            providers: {
              ...current.providers,
              [name]: { ...current.providers[name], ...patch },
            },
          }
        : current,
    );
  };

  const addProvider = (name: string) => {
    if (!name.trim()) return;
    if (runtimeConfig?.providers[name]) {
      showSystemNotice("该提供商名称已存在！", 3000);
      return;
    }
    setRuntimeConfig((current) => {
      if (!current) return current;
      return {
        ...current,
        providers: {
          ...current.providers,
          [name]: {
            base_url: "",
            api_key: "",
            timeout_seconds: 30,
            max_tokens: 2048,
            temperature: 0.7,
          },
        },
      };
    });
  };

  const deleteProvider = async (name: string) => {
    const approved = await confirmAction(`确定要删除提供商「${name}」吗？相关的路由绑定也会被清除。`, { confirmLabel: "删除", danger: true });
    if (!approved) return;
    setRuntimeConfig((current) => {
      if (!current) return current;
      const nextProviders = { ...current.providers };
      delete nextProviders[name];

      return rebindProviderRoutes({ ...current, providers: nextProviders }, name, "");
    });
    // Keep the persisted model catalog aligned with the provider list, so a
    // re-created provider does not inherit a stale model list.
    void commandBus.removeProviderModels(name).then(onCatalogChanged).catch((err) => {
      showSystemNotice(`清理 ${name} 的模型列表失败：${err}`, 5000);
    });
  };

  const renameProvider = (oldName: string, newName: string) => {
    if (!newName.trim() || oldName === newName) return;
    if (runtimeConfig?.providers[newName]) {
      showSystemNotice("该名称已存在！", 3000);
      return;
    }
    setRuntimeConfig((current) => {
      if (!current) return current;
      const nextProviders = { ...current.providers };
      const config = nextProviders[oldName];
      delete nextProviders[oldName];
      nextProviders[newName] = config;

      return rebindProviderRoutes({ ...current, providers: nextProviders }, oldName, newName);
    });
    void commandBus.renameProviderModels(oldName, newName).then(onCatalogChanged).catch((err) => {
      showSystemNotice(`迁移 ${oldName} 的模型列表失败：${err}`, 5000);
    });
  };

  return {
    updateProvider,
    addProvider,
    deleteProvider,
    renameProvider,
  };
}
