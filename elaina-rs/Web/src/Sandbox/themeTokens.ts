export type TheaterStageSurfaceTheme = "adaptive" | "parchment" | "vellum" | "nocturne";

export interface CardAccentPalette {
  accentHex: string;
  accentInkHex: string;
  tintRgba: string;
  borderRgba: string;
  isDarkCard: boolean;
  /** Optional explicit card-authored dialogue/quote ink extracted statically from card prose CSS */
  dialogueHex?: string;
  /** Optional explicit card-authored italic/thought ink extracted statically from card prose CSS */
  actionHex?: string;
}

export const NEUTRAL_LIGHT_ACCENT: CardAccentPalette = {
  accentHex: "#4B5563",
  accentInkHex: "#374151",
  tintRgba: "rgba(107, 114, 128, 0.05)",
  borderRgba: "rgba(148, 163, 184, 0.28)",
  isDarkCard: false,
};

export const NEUTRAL_DARK_ACCENT: CardAccentPalette = {
  accentHex: "#9CA3AF",
  accentInkHex: "#E5E7EB",
  tintRgba: "rgba(255, 255, 255, 0.05)",
  borderRgba: "rgba(148, 163, 184, 0.24)",
  isDarkCard: true,
};

export interface SmartThemeTokenSet {
  colorScheme: "light" | "dark";
  dataTheme: "light" | "dark";
  vars: Record<string, string>;
}

/**
 * Maps Elaina Theater's stage surface themes (`adaptive` / `parchment` / `vellum` / `nocturne`)
 * to SillyTavern's official `--SmartTheme*` CSS custom properties so community light-frontend
 * cards harmonize automatically with the active stage without mutating card-authored CSS.
 */
export const STAGE_SMART_THEME_TOKENS: Record<
  Exclude<TheaterStageSurfaceTheme, "adaptive">,
  SmartThemeTokenSet
> = {
  parchment: {
    colorScheme: "light",
    dataTheme: "light",
    vars: {
      "--elaina-stage-theme": "parchment",
      "--SmartThemeBodyColor": "#2F231D",
      "--SmartThemeEmColor": "#6F5A45",
      "--SmartThemeUnderlineColor": "#8E5E32",
      "--SmartThemeQuoteColor": "#8C2F39",
      "--SmartThemeFastUIBg": "#F6EFE2",
      "--SmartThemeBlurTintColor": "rgba(250, 245, 234, 0.92)",
      "--SmartThemeChatTintColor": "rgba(251, 246, 235, 0.90)",
      "--SmartThemeUserMesBlurTintColor": "rgba(244, 235, 215, 0.85)",
      "--SmartThemeBotMesBlurTintColor": "rgba(250, 245, 234, 0.92)",
      "--SmartThemeBorderColor": "rgba(197, 162, 101, 0.45)",
      "--SmartThemeShadowColor": "rgba(72, 54, 34, 0.14)",
      "--mainFontSize": "15px",
      "--black70a": "rgba(0, 0, 0, 0.7)",
      "--white70a": "rgba(255, 255, 255, 0.7)",
      "--grey70": "rgba(112, 112, 112, 0.7)",
    },
  },
  nocturne: {
    colorScheme: "dark",
    dataTheme: "dark",
    vars: {
      "--elaina-stage-theme": "nocturne",
      "--SmartThemeBodyColor": "#EBE4D8",
      "--SmartThemeEmColor": "#B7AA98",
      "--SmartThemeUnderlineColor": "#D5B178",
      "--SmartThemeQuoteColor": "#EAA1A7",
      "--SmartThemeFastUIBg": "#1B1917",
      "--SmartThemeBlurTintColor": "rgba(28, 25, 23, 0.92)",
      "--SmartThemeChatTintColor": "rgba(31, 28, 25, 0.92)",
      "--SmartThemeUserMesBlurTintColor": "rgba(42, 37, 33, 0.88)",
      "--SmartThemeBotMesBlurTintColor": "rgba(28, 25, 23, 0.92)",
      "--SmartThemeBorderColor": "rgba(205, 174, 122, 0.28)",
      "--SmartThemeShadowColor": "rgba(0, 0, 0, 0.48)",
      "--mainFontSize": "15px",
      "--black70a": "rgba(0, 0, 0, 0.7)",
      "--white70a": "rgba(255, 255, 255, 0.7)",
      "--grey70": "rgba(112, 112, 112, 0.7)",
    },
  },
  vellum: {
    colorScheme: "light",
    dataTheme: "light",
    vars: {
      "--elaina-stage-theme": "vellum",
      "--SmartThemeBodyColor": "#262422",
      "--SmartThemeEmColor": "#6B6762",
      "--SmartThemeUnderlineColor": "#4A5A8C",
      "--SmartThemeQuoteColor": "#8E354A",
      "--SmartThemeFastUIBg": "#F5F4F1",
      "--SmartThemeBlurTintColor": "rgba(250, 249, 247, 0.94)",
      "--SmartThemeChatTintColor": "rgba(255, 255, 255, 0.92)",
      "--SmartThemeUserMesBlurTintColor": "rgba(242, 241, 238, 0.90)",
      "--SmartThemeBotMesBlurTintColor": "rgba(255, 255, 255, 0.94)",
      "--SmartThemeBorderColor": "rgba(156, 152, 146, 0.34)",
      "--SmartThemeShadowColor": "rgba(28, 26, 24, 0.10)",
      "--mainFontSize": "15px",
      "--black70a": "rgba(0, 0, 0, 0.7)",
      "--white70a": "rgba(255, 255, 255, 0.7)",
      "--grey70": "rgba(112, 112, 112, 0.7)",
    },
  },
};

function buildAdaptiveSmartThemeTokens(accent?: CardAccentPalette | null): SmartThemeTokenSet {
  const isDark = Boolean(accent?.isDarkCard);
  if (isDark) {
    const resolved = accent ?? NEUTRAL_DARK_ACCENT;
    return {
      colorScheme: "dark",
      dataTheme: "dark",
      vars: {
        "--elaina-stage-theme": "adaptive",
        "--card-accent": resolved.accentHex || NEUTRAL_DARK_ACCENT.accentHex,
        "--card-accent-ink": resolved.accentInkHex || NEUTRAL_DARK_ACCENT.accentInkHex,
        "--card-tint": resolved.tintRgba || NEUTRAL_DARK_ACCENT.tintRgba,
        "--card-border": resolved.borderRgba || NEUTRAL_DARK_ACCENT.borderRgba,
        "--SmartThemeBodyColor": "#E5E7EB",
        "--SmartThemeEmColor": "#9CA3AF",
        "--SmartThemeUnderlineColor": resolved.accentHex || NEUTRAL_DARK_ACCENT.accentHex,
        "--SmartThemeQuoteColor": resolved.accentInkHex || "#E5E7EB",
        "--SmartThemeFastUIBg": "#141518",
        "--SmartThemeBlurTintColor": "rgba(27, 29, 34, 0.94)",
        "--SmartThemeChatTintColor": "rgba(27, 29, 34, 0.92)",
        "--SmartThemeUserMesBlurTintColor": "rgba(38, 41, 49, 0.88)",
        "--SmartThemeBotMesBlurTintColor": "rgba(27, 29, 34, 0.94)",
        "--SmartThemeBorderColor": resolved.borderRgba || NEUTRAL_DARK_ACCENT.borderRgba,
        "--SmartThemeShadowColor": "rgba(0, 0, 0, 0.50)",
        "--mainFontSize": "15px",
        "--black70a": "rgba(0, 0, 0, 0.7)",
        "--white70a": "rgba(255, 255, 255, 0.7)",
        "--grey70": "rgba(112, 112, 112, 0.7)",
      },
    };
  }

  const resolved = accent ?? NEUTRAL_LIGHT_ACCENT;
  return {
    colorScheme: "light",
    dataTheme: "light",
    vars: {
      "--elaina-stage-theme": "adaptive",
      "--card-accent": resolved.accentHex || NEUTRAL_LIGHT_ACCENT.accentHex,
      "--card-accent-ink": resolved.accentInkHex || NEUTRAL_LIGHT_ACCENT.accentInkHex,
      "--card-tint": resolved.tintRgba || NEUTRAL_LIGHT_ACCENT.tintRgba,
      "--card-border": resolved.borderRgba || NEUTRAL_LIGHT_ACCENT.borderRgba,
      "--SmartThemeBodyColor": "#1F2328",
      "--SmartThemeEmColor": "#6B7280",
      "--SmartThemeUnderlineColor": resolved.accentHex || NEUTRAL_LIGHT_ACCENT.accentHex,
      "--SmartThemeQuoteColor": resolved.accentInkHex || "#374151",
      "--SmartThemeFastUIBg": "#F7F8FA",
      "--SmartThemeBlurTintColor": "rgba(247, 248, 250, 0.94)",
      "--SmartThemeChatTintColor": "rgba(255, 255, 255, 0.96)",
      "--SmartThemeUserMesBlurTintColor": "rgba(243, 244, 246, 0.92)",
      "--SmartThemeBotMesBlurTintColor": "rgba(255, 255, 255, 0.96)",
      "--SmartThemeBorderColor": resolved.borderRgba || "rgba(148, 163, 184, 0.28)",
      "--SmartThemeShadowColor": "rgba(15, 23, 42, 0.08)",
      "--mainFontSize": "15px",
      "--black70a": "rgba(0, 0, 0, 0.7)",
      "--white70a": "rgba(255, 255, 255, 0.7)",
      "--grey70": "rgba(112, 112, 112, 0.7)",
    },
  };
}

export function resolveSmartThemeTokens(
  theme?: TheaterStageSurfaceTheme | string | null,
  accent?: CardAccentPalette | null,
): SmartThemeTokenSet {
  if (theme === "adaptive") {
    return buildAdaptiveSmartThemeTokens(accent);
  }
  if (theme === "nocturne" || theme === "vellum" || theme === "parchment") {
    const base = STAGE_SMART_THEME_TOKENS[theme];
    if (!accent || theme === "parchment") return base;
    return {
      ...base,
      vars: {
        ...base.vars,
        "--card-accent": accent.accentHex,
        "--card-accent-ink": accent.accentInkHex,
        "--card-tint": accent.tintRgba,
        "--card-border": accent.borderRgba,
        "--SmartThemeQuoteColor": accent.accentInkHex || base.vars["--SmartThemeQuoteColor"],
        "--SmartThemeBorderColor": accent.borderRgba || base.vars["--SmartThemeBorderColor"],
        "--SmartThemeUnderlineColor": accent.accentHex || base.vars["--SmartThemeUnderlineColor"],
      },
    };
  }
  return STAGE_SMART_THEME_TOKENS.parchment;
}

export function buildSmartThemeCssBlock(
  theme?: TheaterStageSurfaceTheme | string | null,
  selector = ":root",
  accent?: CardAccentPalette | null,
): string {
  const spec = resolveSmartThemeTokens(theme, accent);
  const decls = Object.entries(spec.vars)
    .map(([k, v]) => `  ${k}: ${v};`)
    .join("\n");
  return `${selector} {\n  color-scheme: ${spec.colorScheme};\n${decls}\n}`;
}
