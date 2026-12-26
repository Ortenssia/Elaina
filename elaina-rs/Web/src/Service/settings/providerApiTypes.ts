import type { ProviderApiType, ProviderConfig } from "../tts";

export const PROVIDER_API_TYPES: { value: ProviderApiType; label: string; baseUrl: string; hint: string }[] = [
  { value: "openai_chat", label: "OpenAI · Chat Completions（兼容接口）", baseUrl: "https://api.openai.com/v1", hint: "适用于 OpenAI、DeepSeek、通义、智谱、Kimi 等兼容服务；填写 Base URL，不包含 /chat/completions。" },
  { value: "openai_responses", label: "OpenAI · Responses", baseUrl: "https://api.openai.com/v1", hint: "使用 Responses API。填写 Base URL，不包含 /responses；需选择服务支持的模型。" },
  { value: "anthropic", label: "Anthropic · Claude Messages", baseUrl: "https://api.anthropic.com/v1", hint: "Claude 原生 Messages 接口；支持对话、识图与工具调用，向量记忆请另选嵌入服务。" },
  { value: "gemini", label: "Google · Gemini", baseUrl: "https://generativelanguage.googleapis.com/v1beta", hint: "Google AI Studio 接口（API Key）。支持对话、识图、原生生图（gemini-*-image / imagen）、工具与嵌入；如需 Vertex AI 请选择「Google · Vertex AI」。" },
  { value: "vertex_ai", label: "Google · Vertex AI", baseUrl: "https://aiplatform.googleapis.com/v1/publishers/google", hint: "Vertex AI 原生接口（安全阈值 OFF）。支持对话、识图、原生生图（Gemini Image / Imagen）与嵌入；支持 Express Key（AQ.…）、OAuth Bearer（ya29.…）或 Service Account JSON 自动续期。" },
  { value: "ollama", label: "Ollama · 原生接口", baseUrl: "http://127.0.0.1:11434", hint: "本地 Ollama 服务，无需填写 /api/chat；可不填密钥。工具使用自动选择，不支持强制指定工具。" },
  { value: "azure_openai", label: "Azure OpenAI · v1", baseUrl: "", hint: "填写资源地址或以 /openai/v1 结尾的地址；模型列表中手动添加部署名称。使用 v1 接口，无需 api-version。" },
  { value: "comfyui", label: "ComfyUI · 本地/云端工作流生图", baseUrl: "http://127.0.0.1:8188", hint: "本地或云端 ComfyUI 服务地址（默认 http://127.0.0.1:8188）；仅用于插画生图，支持导入 Anima3 / Flux / SDXL 等任意 API 格式工作流 JSON，本机通常无需密钥。" },
];

export const providerApiInfo = (type?: ProviderApiType) => PROVIDER_API_TYPES.find((entry) => entry.value === (type ?? "openai_chat")) ?? PROVIDER_API_TYPES[0];

export const PROVIDER_PRESETS: { name: string; apiType: ProviderApiType; baseUrl: string }[] = [
  { name: "OpenAI", apiType: "openai_chat", baseUrl: "https://api.openai.com/v1" },
  { name: "Claude", apiType: "anthropic", baseUrl: "https://api.anthropic.com/v1" },
  { name: "Gemini", apiType: "gemini", baseUrl: "https://generativelanguage.googleapis.com/v1beta" },
  { name: "Vertex AI", apiType: "vertex_ai", baseUrl: "https://aiplatform.googleapis.com/v1/publishers/google" },
  { name: "DeepSeek", apiType: "openai_chat", baseUrl: "https://api.deepseek.com" },
  { name: "通义千问 · 中国内地", apiType: "openai_chat", baseUrl: "https://dashscope.aliyuncs.com/compatible-mode/v1" },
  { name: "智谱 GLM", apiType: "openai_chat", baseUrl: "https://open.bigmodel.cn/api/paas/v4" },
  { name: "Kimi · 中国内地", apiType: "openai_chat", baseUrl: "https://api.moonshot.cn/v1" },
  { name: "OpenRouter", apiType: "openai_chat", baseUrl: "https://openrouter.ai/api/v1" },
  { name: "硅基流动 · 中国内地", apiType: "openai_chat", baseUrl: "https://api.siliconflow.cn/v1" },
  { name: "Ollama", apiType: "ollama", baseUrl: "http://127.0.0.1:11434" },
  { name: "LM Studio", apiType: "openai_chat", baseUrl: "http://127.0.0.1:1234/v1" },
  { name: "ComfyUI（本机）", apiType: "comfyui", baseUrl: "http://127.0.0.1:8188" },
  { name: "Azure OpenAI", apiType: "azure_openai", baseUrl: "" },
];

/** Only replace an empty/default endpoint when changing format; keep custom gateways. */
export function changeProviderApi(config: ProviderConfig, apiType: ProviderApiType): ProviderConfig {
  const previous = providerApiInfo(config.api_type);
  const base_url = !config.base_url.trim() || config.base_url === previous.baseUrl ? providerApiInfo(apiType).baseUrl : config.base_url;
  const keepKeys = base_url === config.base_url;
  return {
    ...config,
    api_type: apiType,
    base_url,
    api_key: keepKeys ? config.api_key : "",
    ...(keepKeys ? {} : { api_keys: [] }),
  };
}
