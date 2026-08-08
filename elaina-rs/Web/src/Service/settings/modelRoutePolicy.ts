export interface ProviderScopedModelRoute {
  provider: string;
  thinking_mode?: string | null;
}

export const patchProviderScopedModelRoute = <T extends ProviderScopedModelRoute>(
  current: T,
  patch: Partial<T>,
): T => {
  const next = { ...current, ...patch } as T;
  const providerChanged = typeof patch.provider === "string"
    && patch.provider !== current.provider;
  const suppliesThinkingMode = Object.prototype.hasOwnProperty.call(patch, "thinking_mode");
  if (providerChanged && !suppliesThinkingMode) {
    delete next.thinking_mode;
  }
  return next;
};
