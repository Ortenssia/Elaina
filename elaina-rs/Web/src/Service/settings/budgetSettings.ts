import type { RuntimeConfig } from "../tts";
import { activeRequestModels, modelParameters } from "./modelParameters";

export const MAX_BUDGET_INTEGER = 0xffffffff;

/** Shared by the form and Save: invalid drafts must never reach JSON as null. */
export function budgetErrors(config: RuntimeConfig): string[] {
  const errors: string[] = [];
  const integer = (value: number, label: string, min = 0) => {
    if (!Number.isInteger(value) || value < min || value > MAX_BUDGET_INTEGER) {
      errors.push(`${label}须为 ${min}～${MAX_BUDGET_INTEGER} 的整数。`);
    }
  };
  const memory = config.memory;
  if (memory) {
    integer(memory.contextWindowTokens, "记忆选取总预算", 1);
    integer(memory.reservedOutputTokens, "输出预留");
    integer(memory.systemPromptTokens, "系统提示词预留");
    integer(memory.minDialogueTokens, "历史对话最低预留");
    integer(memory.maxLoreChars, "世界书字符上限");
    integer(memory.maxLoreEntries, "世界书条目上限");
    if (memory.contextWindowTokens < memory.reservedOutputTokens + memory.systemPromptTokens + memory.minDialogueTokens) {
      errors.push("记忆总预算须容纳输出、系统提示词和历史对话的预留之和。");
    }
    for (const [value, label, max] of [
      [memory.factsRatio, "事实分配比例", 0.6],
      [memory.loreRatio, "世界书分配比例", 0.6],
      [memory.relevantHistoryRatio, "相关历史分配比例", 0.8],
    ] as const) {
      if (!Number.isFinite(value) || value < 0 || value > max) errors.push(`${label}须在 0～${max * 100}% 之间。`);
    }
    if (memory.requestContextWindowTokens != null) {
      integer(memory.requestContextWindowTokens, "完整请求上限", 1);
      const output = Math.max(memory.reservedOutputTokens, ...activeRequestModels(config).filter((entry) => entry.generation).map((entry) => modelParameters(config.providers[entry.provider], entry.model).max_tokens));
      if (memory.requestContextWindowTokens <= output) errors.push("完整请求上限须大于启用模型的输出上限与输出预留，给输入留下空间。");
    }
  }
  for (const [name, provider] of Object.entries(config.providers)) {
    for (const [model, params] of Object.entries(provider.model_parameters ?? {})) {
      if (params.max_tokens !== undefined) integer(params.max_tokens, `${name} · ${model} 最大输出`, 1);
      if (params.timeout_seconds !== undefined) integer(params.timeout_seconds, `${name} · ${model} 等待时间`, 1);
      if (params.temperature !== undefined && (!Number.isFinite(params.temperature) || params.temperature < 0 || params.temperature > 2)) {
        errors.push(`${name} · ${model} 采样温度须在 0～2 之间。`);
      }
    }
    integer(provider.max_tokens, `${name} 最大输出`, 1);
    integer(provider.timeout_seconds, `${name} 等待时间`, 1);
    if (!Number.isFinite(provider.temperature) || provider.temperature < 0 || provider.temperature > 2) {
      errors.push(`${name} 采样温度须在 0～2 之间，具体支持范围以提供商为准。`);
    }
  }
  if (config.agent_runtime) integer(config.agent_runtime.max_iterations, "Agent 工具调用上限");
  return errors;
}
