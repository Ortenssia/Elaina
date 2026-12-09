export type ModelVendorId =
  | "openai"
  | "anthropic"
  | "google"
  | "deepseek"
  | "qwen"
  | "zhipu"
  | "ollama"
  | "generic";

export function detectModelVendor(provider?: string | null, model?: string | null): ModelVendorId {
  const hay = `${provider ?? ""} ${model ?? ""}`.toLowerCase();
  if (hay.includes("deepseek")) return "deepseek";
  if (hay.includes("claude") || hay.includes("anthropic")) return "anthropic";
  if (hay.includes("gemini") || hay.includes("google") || hay.includes("vertex")) return "google";
  if (hay.includes("gpt") || hay.includes("openai") || /\bo[134](?:-|$)/.test(hay)) return "openai";
  if (hay.includes("qwen") || hay.includes("dashscope") || hay.includes("alibaba")) return "qwen";
  if (hay.includes("glm") || hay.includes("zhipu")) return "zhipu";
  if (hay.includes("ollama") || hay.includes("local")) return "ollama";
  return "generic";
}

export function formatShortModelName(model?: string | null): string {
  const raw = (model ?? "").trim();
  if (!raw) return "未配置模型";
  const lastSlash = raw.lastIndexOf("/");
  const clean = lastSlash >= 0 ? raw.slice(lastSlash + 1) : raw;
  return clean.length > 26 ? `${clean.slice(0, 24)}…` : clean;
}

/**
 * Engraved monochrome/sepia-compatible SVG vendor emblems harmonized with sunlit parchment.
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
  const normalizedOverride = (vendorOverride ?? "").trim().toLowerCase() as ModelVendorId;
  const validOverrides: ModelVendorId[] = [
    "openai",
    "anthropic",
    "google",
    "deepseek",
    "qwen",
    "zhipu",
    "ollama",
    "generic",
  ];
  const vendor = validOverrides.includes(normalizedOverride)
    ? normalizedOverride
    : detectModelVendor(provider, model);
  const common = {
    viewBox: "0 0 20 20",
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.5,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const,
    className,
    "aria-hidden": true as const,
  };

  switch (vendor) {
    case "deepseek":
      return (
        <svg {...common}>
          <path d="M3.5 11.5 C5 7.5 9.5 6 14 7.5 C15.8 8.1 16.8 9.2 17 10.5 C15.2 10.2 14.2 11 13.5 12.2 C11.8 14.8 7.5 15.2 4.5 13.2 Z" />
          <path d="M3 10.5 L5.2 11.2 M12.2 9.3 h.01" strokeWidth={1.7} />
        </svg>
      );
    case "anthropic":
      return (
        <svg {...common}>
          <path d="M6.2 15.5 L10 4.5 L13.8 15.5" />
          <path d="M7.6 11.6 H12.4" />
          <path d="M13.5 5.2 L16.2 15.5" strokeOpacity="0.65" />
        </svg>
      );
    case "google":
      return (
        <svg {...common}>
          <path
            d="M10 2.8 C10.6 7.1 12.9 9.4 17.2 10 C12.9 10.6 10.6 12.9 10 17.2 C9.4 12.9 7.1 10.6 2.8 10 C7.1 9.4 9.4 7.1 10 2.8 Z"
            fill="currentColor"
            fillOpacity="0.16"
          />
        </svg>
      );
    case "openai":
      return (
        <svg {...common}>
          <polygon points="10,3 15.8,6.5 15.8,13.5 10,17 4.2,13.5 4.2,6.5" />
          <circle cx="10" cy="10" r="2.6" />
          <path d="M10 3 V7.4 M15.8 6.5 L12.2 8.7 M15.8 13.5 L12.2 11.3 M10 17 V12.6 M4.2 13.5 L7.8 11.3 M4.2 6.5 L7.8 8.7" strokeOpacity="0.55" />
        </svg>
      );
    case "qwen":
      return (
        <svg {...common}>
          <circle cx="9.6" cy="9.6" r="5.5" />
          <path d="M13.4 13.4 L16.8 16.8" strokeWidth={1.8} />
          <circle cx="9.6" cy="9.6" r="1.6" fill="currentColor" stroke="none" />
        </svg>
      );
    case "zhipu":
      return (
        <svg {...common}>
          <path d="M4.5 5.5 H15.5 L4.5 14.5 H15.5" />
          <circle cx="15.5" cy="5.5" r="1.1" fill="currentColor" stroke="none" />
        </svg>
      );
    case "ollama":
      return (
        <svg {...common}>
          <rect x="5" y="7" width="10" height="8.5" rx="4" />
          <path d="M7.2 7 V4.2 M12.8 7 V4.2" />
          <circle cx="8.2" cy="11" r="0.8" fill="currentColor" stroke="none" />
          <circle cx="11.8" cy="11" r="0.8" fill="currentColor" stroke="none" />
        </svg>
      );
    case "generic":
    default:
      return (
        <svg {...common}>
          <circle cx="10" cy="10" r="6.5" strokeOpacity="0.65" />
          <path d="M10 4.5 L11.4 8.6 L15.5 10 L11.4 11.4 L10 15.5 L8.6 11.4 L4.5 10 L8.6 8.6 Z" fill="currentColor" fillOpacity="0.2" />
        </svg>
      );
  }
}
