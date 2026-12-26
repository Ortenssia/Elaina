// Official AI vendor icons offline-bundled from @lobehub/icons-static-svg (MIT).
// Pure-color official SVGs render via isolated <img src="data:image/svg+xml,...">
// to eliminate SVG <defs> gradient ID collisions across dropdown lists.
import {
  COLOR_VENDOR_ICON_DATA_URLS,
  type ColorVendorIconKey,
} from "../../assets/vendor-icons/index";

export type ModelVendorId =
  | "openai"
  | "anthropic"
  | "google"
  | "deepseek"
  | "xai"
  | "moonshot"
  | "qwen"
  | "zhipu"
  | "minimax"
  | "bytedance"
  | "meta"
  | "mistral"
  | "novelai"
  | "stepfun"
  | "yi"
  | "tencent"
  | "baidu"
  | "cohere"
  | "perplexity"
  | "nvidia"
  | "microsoft"
  | "amazon"
  | "ollama"
  | "openrouter"
  | "siliconflow"
  | "generic";

export const MODEL_VENDOR_OPTIONS: ReadonlyArray<{ id: ModelVendorId; label: string }> = [
  { id: "google", label: "Google / Gemini" },
  { id: "anthropic", label: "Anthropic / Claude" },
  { id: "openai", label: "OpenAI / GPT" },
  { id: "deepseek", label: "DeepSeek" },
  { id: "xai", label: "xAI / Grok" },
  { id: "moonshot", label: "Moonshot / Kimi" },
  { id: "qwen", label: "通义千问 Qwen" },
  { id: "zhipu", label: "智谱 GLM / Z.AI" },
  { id: "minimax", label: "MiniMax" },
  { id: "bytedance", label: "豆包 / ByteDance" },
  { id: "meta", label: "Meta / Llama" },
  { id: "mistral", label: "Mistral" },
  { id: "novelai", label: "NovelAI" },
  { id: "stepfun", label: "阶跃星辰 StepFun" },
  { id: "yi", label: "零一万物 Yi" },
  { id: "tencent", label: "腾讯混元 Hunyuan" },
  { id: "baidu", label: "百度文心 ERNIE" },
  { id: "cohere", label: "Cohere / Command" },
  { id: "perplexity", label: "Perplexity / Sonar" },
  { id: "nvidia", label: "NVIDIA / Nemotron" },
  { id: "microsoft", label: "Microsoft / Phi" },
  { id: "amazon", label: "Amazon / Nova" },
  { id: "ollama", label: "Ollama / 本地" },
  { id: "openrouter", label: "OpenRouter 聚合" },
  { id: "siliconflow", label: "硅基流动 SiliconFlow" },
  { id: "generic", label: "通用模型芯片" },
];

const VALID_VENDOR_ID_SET = new Set<string>(MODEL_VENDOR_OPTIONS.map((item) => item.id));

const OPENAI_O_SERIES_RE =
  /(?:^|[/:_\]\s])o[134](?:-(?:mini|pro|preview|high|low|medium)|$)/;
const BYTEDANCE_SEED_RE = /(?:^|[/:_\]\s])seed(?:[-_.]?\d|-oss|-coder|-thinking)/;
const STEPFUN_MODEL_RE = /(?:^|[/:_\]\s])step-\d/;
const YI_MODEL_RE =
  /(?:^|[/:_\]\s])yi-(?:large|medium|lightning|vision|spark|coder|34b|9b|6b|\d)/;
const MICROSOFT_PHI_RE = /(?:^|[/:_\]\s])phi[-_]?\d/;
const AMAZON_NOVA_RE = /(?:^|[/:_\]\s])nova-(?:pro|lite|micro|premier|canvas|reel)/;

/**
 * Strip leading relay/channel bracket tags such as `[官Ais]`, `[Kiro-企业正价]`,
 * `[官max-code-按量计费]`, `【反代】` so model-family detection and short display names
 * focus on the actual model slug.
 */
export function stripModelRelayPrefixes(raw?: string | null): string {
  let s = (raw ?? "").trim();
  while (s.length > 0) {
    const stripped = s.replace(/^(?:\[[^\]]{1,48}\]|【[^】]{1,48}】)\s*/, "");
    if (stripped === s) break;
    s = stripped.trimStart();
  }
  return s;
}

/**
 * Stage 1: Detect vendor strictly from the model ID / org namespace.
 * Returns `null` if the model string does not identify a known model family.
 */
function detectVendorFromModel(model?: string | null): ModelVendorId | null {
  const rawLower = (model ?? "").trim().toLowerCase();
  if (!rawLower) return null;
  const clean = stripModelRelayPrefixes(rawLower);
  const hay = clean || rawLower;

  if (hay.includes("deepseek")) return "deepseek";
  if (hay.includes("claude") || hay.includes("anthropic/")) return "anthropic";
  if (
    hay.includes("gemini") ||
    hay.includes("gemma") ||
    hay.includes("imagen") ||
    hay.includes("nano-banana") ||
    hay.includes("lyria-") ||
    hay.includes("google/") ||
    hay.includes("antigravity-") ||
    hay.includes("deep-research-") ||
    /(?:^|[/:_\]\s])veo[-_]?\d/.test(hay)
  ) {
    return "google";
  }
  if (
    hay.includes("gpt") ||
    hay.includes("chatgpt") ||
    hay.includes("codex") ||
    hay.includes("dall-e") ||
    hay.includes("dalle") ||
    hay.includes("sora") ||
    hay.includes("whisper") ||
    hay.includes("tts-1") ||
    hay.includes("text-embedding-3") ||
    hay.includes("openai/") ||
    OPENAI_O_SERIES_RE.test(hay)
  ) {
    return "openai";
  }
  if (hay.includes("grok") || hay.includes("x-ai/") || hay.includes("xai/")) return "xai";
  if (hay.includes("kimi") || hay.includes("moonshot")) return "moonshot";
  if (
    hay.includes("qwen") ||
    hay.includes("qwq") ||
    hay.includes("qvq") ||
    hay.includes("tongyi") ||
    hay.includes("wanx") ||
    /(?:^|[/:_\]\s])wan2\./.test(hay)
  ) {
    return "qwen";
  }
  if (
    hay.includes("glm") ||
    hay.includes("chatglm") ||
    hay.includes("cogview") ||
    hay.includes("cogvideo") ||
    hay.includes("codegeex") ||
    hay.includes("zai-org/") ||
    hay.includes("z-ai/") ||
    hay.includes("zhipu")
  ) {
    return "zhipu";
  }
  if (hay.includes("minimax") || hay.includes("abab")) return "minimax";
  if (
    hay.includes("doubao") ||
    hay.includes("skylark") ||
    hay.includes("bytedance/") ||
    hay.includes("volcengine/") ||
    BYTEDANCE_SEED_RE.test(hay)
  ) {
    return "bytedance";
  }
  if (/(?:^|[/:_.\-\]\s])llama/.test(hay) || hay.includes("meta-llama/") || hay.includes("meta/")) {
    return "meta";
  }
  if (
    hay.includes("mistral") ||
    hay.includes("mixtral") ||
    hay.includes("codestral") ||
    hay.includes("pixtral") ||
    hay.includes("ministral") ||
    hay.includes("devstral") ||
    hay.includes("magistral")
  ) {
    return "mistral";
  }
  if (hay.includes("nai-diffusion") || hay.includes("novelai")) return "novelai";
  if (hay.includes("stepfun") || STEPFUN_MODEL_RE.test(hay)) return "stepfun";
  if (hay.includes("01-ai/") || YI_MODEL_RE.test(hay)) return "yi";
  if (hay.includes("hunyuan")) return "tencent";
  if (hay.includes("ernie") || hay.includes("wenxin")) return "baidu";
  if (
    hay.includes("command-r") ||
    hay.includes("command-a") ||
    hay.includes("c4ai") ||
    hay.includes("cohere/")
  ) {
    return "cohere";
  }
  if (hay.includes("sonar") || hay.includes("perplexity/")) return "perplexity";
  if (hay.includes("nemotron") || hay.includes("nvidia/")) return "nvidia";
  if (hay.includes("microsoft/") || MICROSOFT_PHI_RE.test(hay)) return "microsoft";
  if (hay.includes("amazon/") || AMAZON_NOVA_RE.test(hay)) return "amazon";

  return null;
}

/**
 * Stage 2: Provider-name fallback used ONLY when the model ID itself does not reveal
 * a recognized model family. Never matches generic substrings like bare `"local"`.
 */
function detectVendorFromProvider(provider?: string | null): ModelVendorId | null {
  const prov = (provider ?? "").trim().toLowerCase();
  if (!prov) return null;

  if (prov.includes("deepseek")) return "deepseek";
  if (prov.includes("anthropic") || prov.includes("claude")) return "anthropic";
  if (prov.includes("gemini") || prov.includes("google") || prov.includes("vertex")) {
    return "google";
  }
  if (prov.includes("openai") || prov.includes("azure")) return "openai";
  if (prov.includes("xai") || prov.includes("x.ai") || prov.includes("grok")) return "xai";
  if (prov.includes("moonshot") || prov.includes("kimi") || prov.includes("月之暗面")) {
    return "moonshot";
  }
  if (
    prov.includes("qwen") ||
    prov.includes("dashscope") ||
    prov.includes("alibaba") ||
    prov.includes("通义") ||
    prov.includes("千问") ||
    prov.includes("阿里云")
  ) {
    return "qwen";
  }
  if (prov.includes("zhipu") || prov.includes("glm") || prov.includes("bigmodel") || prov.includes("智谱")) {
    return "zhipu";
  }
  if (prov.includes("minimax") || prov.includes("海螺")) return "minimax";
  if (
    prov.includes("doubao") ||
    prov.includes("bytedance") ||
    prov.includes("volc") ||
    prov.includes("豆包") ||
    prov.includes("火山")
  ) {
    return "bytedance";
  }
  if (prov.includes("ollama") || prov.includes("lm studio") || prov.includes("lmstudio")) {
    return "ollama";
  }
  if (prov.includes("mistral")) return "mistral";
  if (prov.includes("meta") || /\bllama\b/.test(prov)) return "meta";
  if (prov.includes("novelai")) return "novelai";
  if (prov.includes("stepfun") || prov.includes("阶跃")) return "stepfun";
  if (prov.includes("01.ai") || prov.includes("零一")) return "yi";
  if (prov.includes("tencent") || prov.includes("hunyuan") || prov.includes("混元")) {
    return "tencent";
  }
  if (prov.includes("baidu") || prov.includes("ernie") || prov.includes("文心") || prov.includes("千帆")) {
    return "baidu";
  }
  if (prov.includes("cohere")) return "cohere";
  if (prov.includes("perplexity")) return "perplexity";
  if (prov.includes("nvidia")) return "nvidia";
  if (prov.includes("openrouter")) return "openrouter";
  if (prov.includes("siliconflow") || prov.includes("硅基流动")) return "siliconflow";

  return null;
}

/**
 * Two-stage vendor detection:
 * 1) Model family / org prefix FIRST (so relay/aggregator provider names never override the model icon).
 * 2) Provider name ONLY as fallback when the model ID is opaque/custom.
 * 3) Distinct non-star `generic` chip fallback.
 */
export function detectModelVendor(provider?: string | null, model?: string | null): ModelVendorId {
  return detectVendorFromModel(model) ?? detectVendorFromProvider(provider) ?? "generic";
}

export function formatShortModelName(model?: string | null): string {
  const raw = (model ?? "").trim();
  if (!raw) return "未配置模型";
  const withoutPrefix = stripModelRelayPrefixes(raw) || raw;
  const lastSlash = withoutPrefix.lastIndexOf("/");
  const clean = lastSlash >= 0 ? withoutPrefix.slice(lastSlash + 1) : withoutPrefix;
  return clean.length > 26 ? `${clean.slice(0, 24)}…` : clean;
}

function getColorVendorIconUrl(vendor: ModelVendorId): string | undefined {
  return COLOR_VENDOR_ICON_DATA_URLS[vendor as ColorVendorIconKey];
}

/**
 * Authentic offline-bundled official AI vendor logos (@lobehub/icons-static-svg, MIT).
 * - Pure-color official marks render via isolated data-URI <img> (zero SVG <defs> ID collisions).
 * - Monochrome & currentColor-accented official marks render exact official paths with
 *   fill="currentColor" so they stay razor-sharp across both light parchment and dark nocturne themes.
 */
export function TheaterVendorLogo({
  provider,
  model,
  vendorOverride,
  className = "h-3.5 w-3.5 shrink-0",
}: {
  provider?: string | null;
  model?: string | null;
  vendorOverride?: string | null;
  className?: string;
}) {
  const normalizedOverride = (vendorOverride ?? "").trim().toLowerCase();
  const vendor: ModelVendorId = VALID_VENDOR_ID_SET.has(normalizedOverride)
    ? (normalizedOverride as ModelVendorId)
    : detectModelVendor(provider, model);

  const colorUrl = getColorVendorIconUrl(vendor);
  if (colorUrl) {
    return (
      <img
        src={colorUrl}
        alt=""
        aria-hidden="true"
        draggable={false}
        className={`${className} inline-block object-contain select-none`}
      />
    );
  }

  const monoSvgProps = {
    viewBox: "0 0 24 24",
    fill: "currentColor",
    fillRule: "evenodd" as const,
    className,
    "aria-hidden": true as const,
  };

  switch (vendor) {
    case "openai":
      // Official OpenAI mark (openai.svg)
      return (
        <svg {...monoSvgProps}>
          <path d="M9.205 8.658v-2.26c0-.19.072-.333.238-.428l4.543-2.616c.619-.357 1.356-.523 2.117-.523 2.854 0 4.662 2.212 4.662 4.566 0 .167 0 .357-.024.547l-4.71-2.759a.797.797 0 00-.856 0l-5.97 3.473zm10.609 8.8V12.06c0-.333-.143-.57-.429-.737l-5.97-3.473 1.95-1.118a.433.433 0 01.476 0l4.543 2.617c1.309.76 2.189 2.378 2.189 3.948 0 1.808-1.07 3.473-2.76 4.163zM7.802 12.703l-1.95-1.142c-.167-.095-.239-.238-.239-.428V5.899c0-2.545 1.95-4.472 4.591-4.472 1 0 1.927.333 2.712.928L8.23 5.067c-.285.166-.428.404-.428.737v6.898zM12 15.128l-2.795-1.57v-3.33L12 8.658l2.795 1.57v3.33L12 15.128zm1.796 7.23c-1 0-1.927-.332-2.712-.927l4.686-2.712c.285-.166.428-.404.428-.737v-6.898l1.974 1.142c.167.095.238.238.238.428v5.233c0 2.545-1.974 4.472-4.614 4.472zm-5.637-5.303l-4.544-2.617c-1.308-.761-2.188-2.378-2.188-3.948A4.482 4.482 0 014.21 6.327v5.423c0 .333.143.571.428.738l5.947 3.449-1.95 1.118a.432.432 0 01-.476 0zm-.262 3.9c-2.688 0-4.662-2.021-4.662-4.519 0-.19.024-.38.047-.57l4.686 2.71c.286.167.571.167.856 0l5.97-3.448v2.26c0 .19-.07.333-.237.428l-4.543 2.616c-.619.357-1.356.523-2.117.523zm5.899 2.83a5.947 5.947 0 005.827-4.756C22.287 18.339 24 15.84 24 13.296c0-1.665-.713-3.282-1.998-4.448.119-.5.19-.999.19-1.498 0-3.401-2.759-5.947-5.946-5.947-.642 0-1.26.095-1.88.31A5.962 5.962 0 0010.205 0a5.947 5.947 0 00-5.827 4.757C1.713 5.447 0 7.945 0 10.49c0 1.666.713 3.283 1.998 4.448-.119.5-.19 1-.19 1.499 0 3.401 2.759 5.946 5.946 5.946.642 0 1.26-.095 1.88-.309a5.96 5.96 0 004.162 1.713z" />
        </svg>
      );

    case "xai":
      // Official Grok / xAI mark (grok.svg)
      return (
        <svg {...monoSvgProps}>
          <path d="M9.27 15.29l7.978-5.897c.391-.29.95-.177 1.137.272.98 2.369.542 5.215-1.41 7.169-1.951 1.954-4.667 2.382-7.149 1.406l-2.711 1.257c3.889 2.661 8.611 2.003 11.562-.953 2.341-2.344 3.066-5.539 2.388-8.42l.006.007c-.983-4.232.242-5.924 2.75-9.383.06-.082.12-.164.179-.248l-3.301 3.305v-.01L9.267 15.292M7.623 16.723c-2.792-2.67-2.31-6.801.071-9.184 1.761-1.763 4.647-2.483 7.166-1.425l2.705-1.25a7.808 7.808 0 00-1.829-1A8.975 8.975 0 005.984 5.83c-2.533 2.536-3.33 6.436-1.962 9.764 1.022 2.487-.653 4.246-2.34 6.022-.599.63-1.199 1.259-1.682 1.925l7.62-6.815" />
        </svg>
      );

    case "moonshot":
      // Official Kimi mark (kimi-color.svg: #1783FF accent dot + adaptive currentColor K)
      return (
        <svg viewBox="0 0 24 24" className={className} aria-hidden="true">
          <path
            d="M21.846 0a1.923 1.923 0 110 3.846H20.15a.226.226 0 01-.227-.226V1.923C19.923.861 20.784 0 21.846 0z"
            fill="#1783FF"
          />
          <path
            d="M11.065 11.199l7.257-7.2c.137-.136.06-.41-.116-.41H14.3a.164.164 0 00-.117.051l-7.82 7.756c-.122.12-.302.013-.302-.179V3.82c0-.127-.083-.23-.185-.23H3.186c-.103 0-.186.103-.186.23V19.77c0 .128.083.23.186.23h2.69c.103 0 .186-.102.186-.23v-3.25c0-.069.025-.135.069-.178l2.424-2.406a.158.158 0 01.205-.023l6.484 4.772a7.677 7.677 0 003.453 1.283c.108.012.2-.095.2-.23v-3.06c0-.117-.07-.212-.164-.227a5.028 5.028 0 01-2.027-.807l-5.613-4.064c-.117-.078-.132-.279-.028-.381z"
            fill="currentColor"
          />
        </svg>
      );

    case "yi":
      // Official 01.AI Yi mark (yi-color.svg: adaptive currentColor strokes + #00FF25 accent dot)
      return (
        <svg {...monoSvgProps}>
          <path d="M18.62 13.927c.611 0 1.107.505 1.107 1.128v5.817c0 .623-.496 1.128-1.108 1.128a1.118 1.118 0 01-1.108-1.128v-5.817c0-.623.496-1.128 1.108-1.128zM16.59 3.052a1.094 1.094 0 011.562-.129c.466.404.522 1.116.126 1.59l-5.938 7.111v9.147c0 .624-.496 1.129-1.108 1.129a1.118 1.118 0 01-1.108-1.129v-9.477l.003-.088.01-.087c.015-.232.102-.462.261-.654l6.192-7.413zM2.906 2.256a1.094 1.094 0 011.559.157l4.387 5.45a1.142 1.142 0 01-.155 1.587 1.094 1.094 0 01-1.559-.157l-4.387-5.45a1.144 1.144 0 01.06-1.498l.095-.09z" />
          <ellipse cx="20.146" cy="10.692" fill="#00FF25" rx="1.354" ry="1.379" />
        </svg>
      );

    case "novelai":
      // Official NovelAI fountain nib mark (novelai.svg)
      return (
        <svg {...monoSvgProps}>
          <path
            clipRule="evenodd"
            d="M5.861 18.918c-.829-1.368-1.838-2.504-3.04-3.289a.74.74 0 01-.18-1.045C4.817 11.764 8.199 4.378 9.97.359c.264-.601 1.17-.4 1.17.256v10.71a2.719 2.719 0 00-1.35 3.611l-3.935 3.982h.006zm.871 1.678c.415.924.763 1.92 1.04 2.948a.605.605 0 00.582.456h7.748a.61.61 0 00.583-.456 19.585 19.585 0 011.039-2.948l-2.06-2.085-1.718 1.738c.042.158.066.323.066.493 0 .997-.799 1.805-1.784 1.805a1.795 1.795 0 01-1.784-1.805c0-.997.799-1.806 1.784-1.806.15 0 .3.019.438.055l1.736-1.757-.979-.99a2.68 2.68 0 01-2.378 0l-4.3 4.352h-.013zm11.863-1.678c.829-1.368 1.838-2.504 3.04-3.289a.74.74 0 00.18-1.045C19.64 11.764 16.257 4.378 14.485.359c-.264-.601-1.17-.4-1.17.256v10.71a2.719 2.719 0 011.35 3.611l3.935 3.982h-.006z"
          />
        </svg>
      );

    case "ollama":
      // Official Ollama llama mark (ollama.svg)
      return (
        <svg {...monoSvgProps}>
          <path d="M7.905 1.09c.216.085.411.225.588.41.295.306.544.744.734 1.263.191.522.315 1.1.362 1.68a5.054 5.054 0 012.049-.636l.051-.004c.87-.07 1.73.087 2.48.474.101.053.2.11.297.17.05-.569.172-1.134.36-1.644.19-.52.439-.957.733-1.264a1.67 1.67 0 01.589-.41c.257-.1.53-.118.796-.042.401.114.745.368 1.016.737.248.337.434.769.561 1.287.23.934.27 2.163.115 3.645l.053.04.026.019c.757.576 1.284 1.397 1.563 2.35.435 1.487.216 3.155-.534 4.088l-.018.021.002.003c.417.762.67 1.567.724 2.4l.002.03c.064 1.065-.2 2.137-.814 3.19l-.007.01.01.024c.472 1.157.62 2.322.438 3.486l-.006.039a.651.651 0 01-.747.536.648.648 0 01-.54-.742c.167-1.033.01-2.069-.48-3.123a.643.643 0 01.04-.617l.004-.006c.604-.924.854-1.83.8-2.72-.046-.779-.325-1.544-.8-2.273a.644.644 0 01.18-.886l.009-.006c.243-.159.467-.565.58-1.12a4.229 4.229 0 00-.095-1.974c-.205-.7-.58-1.284-1.105-1.683-.595-.454-1.383-.673-2.38-.61a.653.653 0 01-.632-.371c-.314-.665-.772-1.141-1.343-1.436a3.288 3.288 0 00-1.772-.332c-1.245.099-2.343.801-2.67 1.686a.652.652 0 01-.61.425c-1.067.002-1.893.252-2.497.703-.522.39-.878.935-1.066 1.588a4.07 4.07 0 00-.068 1.886c.112.558.331 1.02.582 1.269l.008.007c.212.207.257.53.109.785-.36.622-.629 1.549-.673 2.44-.05 1.018.186 1.902.719 2.536l.016.019a.643.643 0 01.095.69c-.576 1.236-.753 2.252-.562 3.052a.652.652 0 01-1.269.298c-.243-1.018-.078-2.184.473-3.498l.014-.035-.008-.012a4.339 4.339 0 01-.598-1.309l-.005-.019a5.764 5.764 0 01-.177-1.785c.044-.91.278-1.842.622-2.59l.012-.026-.002-.002c-.293-.418-.51-.953-.63-1.545l-.005-.024a5.352 5.352 0 01.093-2.49c.262-.915.777-1.701 1.536-2.269.06-.045.123-.09.186-.132-.159-1.493-.119-2.73.112-3.67.127-.518.314-.95.562-1.287.27-.368.614-.622 1.015-.737.266-.076.54-.059.797.042zm4.116 9.09c.936 0 1.8.313 2.446.855.63.527 1.005 1.235 1.005 1.94 0 .888-.406 1.58-1.133 2.022-.62.375-1.451.557-2.403.557-1.009 0-1.871-.259-2.493-.734-.617-.47-.963-1.13-.963-1.845 0-.707.398-1.417 1.056-1.946.668-.537 1.55-.849 2.485-.849zm0 .896a3.07 3.07 0 00-1.916.65c-.461.37-.722.835-.722 1.25 0 .428.21.829.61 1.134.455.347 1.124.548 1.943.548.799 0 1.473-.147 1.932-.426.463-.28.7-.686.7-1.257 0-.423-.246-.89-.683-1.256-.484-.405-1.14-.643-1.864-.643zm.662 1.21l.004.004c.12.151.095.37-.056.49l-.292.23v.446a.375.375 0 01-.376.373.375.375 0 01-.376-.373v-.46l-.271-.218a.347.347 0 01-.052-.49.353.353 0 01.494-.051l.215.172.22-.174a.353.353 0 01.49.051zm-5.04-1.919c.478 0 .867.39.867.871a.87.87 0 01-.868.871.87.87 0 01-.867-.87.87.87 0 01.867-.872zm8.706 0c.48 0 .868.39.868.871a.87.87 0 01-.868.871.87.87 0 01-.867-.87.87.87 0 01.867-.872zM7.44 2.3l-.003.002a.659.659 0 00-.285.238l-.005.006c-.138.189-.258.467-.348.832-.17.692-.216 1.631-.124 2.782.43-.128.899-.208 1.404-.237l.01-.001.019-.034c.046-.082.095-.161.148-.239.123-.771.022-1.692-.253-2.444-.134-.364-.297-.65-.453-.813a.628.628 0 00-.107-.09L7.44 2.3zm9.174.04l-.002.001a.628.628 0 00-.107.09c-.156.163-.32.45-.453.814-.29.794-.387 1.776-.23 2.572l.058.097.008.014h.03a5.184 5.184 0 011.466.212c.086-1.124.038-2.043-.128-2.722-.09-.365-.21-.643-.349-.832l-.004-.006a.659.659 0 00-.285-.239h-.004z" />
        </svg>
      );

    case "openrouter":
      // Official OpenRouter mark (openrouter.svg)
      return (
        <svg {...monoSvgProps}>
          <path d="M18.654 3.87a5.087 5.087 0 110 10.174L23.7 19.09c.64.641.187 1.737-.72 1.737H8.48a8.479 8.479 0 010-16.958h10.175zM8.479 7.26a5.087 5.087 0 100 10.176 5.087 5.087 0 000-10.175z" />
        </svg>
      );

    case "generic":
    default:
      // Distinct non-star isometric AI chip fallback (never collides with Gemini's 4-point star)
      return (
        <svg
          viewBox="0 0 20 20"
          fill="none"
          stroke="currentColor"
          strokeWidth={1.45}
          strokeLinecap="round"
          strokeLinejoin="round"
          className={className}
          aria-hidden="true"
        >
          <rect
            x="5.6"
            y="5.6"
            width="8.8"
            height="8.8"
            rx="1.8"
            fill="currentColor"
            fillOpacity="0.12"
          />
          <rect x="8.2" y="8.2" width="3.6" height="3.6" rx="0.6" />
          <path
            d="M8.0 3.0 V5.4 M12.0 3.0 V5.4 M8.0 14.6 V17.0 M12.0 14.6 V17.0 M3.0 8.0 H5.4 M3.0 12.0 H5.4 M14.6 8.0 H17.0 M14.6 12.0 H17.0"
            strokeOpacity="0.72"
          />
        </svg>
      );
  }
}
