import type { ModelRequestParameters, ProviderConfig, RuntimeConfig } from "../tts";

export interface ActiveRequestModel {
  provider: string;
  model: string;
  uses: string[];
  generation: boolean;
}

export function activeRequestModels(config: RuntimeConfig): ActiveRequestModel[] {
  const models = new Map<string, ActiveRequestModel>();
  const add = (provider: string | null | undefined, model: string, use: string, generation: boolean) => {
    if (!provider || !model?.trim() || !config.providers[provider]) return;
    const key = JSON.stringify([provider, model]);
    const entry = models.get(key) ?? { provider, model, uses: [], generation: false };
    entry.uses.push(use);
    entry.generation ||= generation;
    models.set(key, entry);
  };
  for (const [key, use] of [["reason_primary", "主推理"], ["reason_backup", "备用推理"], ["vision_primary", "视觉"]] as const) {
    const route = config[key];
    if (route) add(route.provider, route.model, use, true);
  }
  if (config.image_primary) add(config.image_primary.provider, config.image_primary.model, "绘图", false);
  if (config.asr_primary) add(config.asr_primary.provider, config.asr_primary.model, "听写", false);
  if (config.memory) add(config.memory.embeddingProvider, config.memory.embeddingModel, "记忆向量", false);
  return [...models.values()];
}

export function modelParameters(provider: ProviderConfig, model: string): Required<ModelRequestParameters> {
  const override = provider.model_parameters?.[model];
  return {
    max_tokens: override?.max_tokens ?? provider.max_tokens,
    timeout_seconds: override?.timeout_seconds ?? provider.timeout_seconds,
    temperature: override?.temperature ?? provider.temperature,
  };
}
