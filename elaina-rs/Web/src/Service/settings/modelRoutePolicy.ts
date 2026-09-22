export interface ProviderScopedModelRoute {
  provider: string;
  model?: string;
  thinking_mode?: string | null;
  streaming_tools?: boolean;
}

export interface ModelChoiceGroup {
  provider: string;
  models: { id: string; warning?: string }[];
}

export const isModelRouteEnabled = (route?: ProviderScopedModelRoute | null) =>
  Boolean(route?.provider.trim() && route?.model?.trim());

export const patchProviderScopedModelRoute = <T extends ProviderScopedModelRoute>(
  current: T,
  patch: Partial<T>,
): T => {
  const next = { ...current, ...patch } as T;
  const providerChanged = typeof patch.provider === "string"
    && patch.provider !== current.provider;
  const modelChanged = typeof patch.model === "string"
    && patch.model !== current.model;
  const suppliesThinkingMode = Object.prototype.hasOwnProperty.call(patch, "thinking_mode");
  if (providerChanged && !suppliesThinkingMode) {
    delete next.thinking_mode;
  }
  const suppliesStreamingTools = Object.prototype.hasOwnProperty.call(patch, "streaming_tools");
  if ((providerChanged || modelChanged) && !suppliesStreamingTools) {
    delete next.streaming_tools;
  }
  return next;
};
