/**
 * Single source of truth for Theater `.elaina-md-*` Markdown CSS shared between:
 * - `"shadow"`: `TheaterLightShadowWidget` Shadow DOM (`--SmartTheme*` tokens)
 * - `"main"`:   Main-DOM containers such as `.theater-grimoire-foldout-md` (`--th-*` tokens)
 *
 * Eliminates heading scale, blockquote border, and code-block font drift between
 * Modern/TavernCompat Shadow DOM blocks and Grimoire Parchment foldouts.
 */

export type SharedMarkdownCssMode = "shadow" | "main";

export interface SharedMarkdownCssOptions {
  /** Only consulted in `"shadow"` mode where `--th-*` main-DOM tokens are not active. */
  isDark?: boolean;
}

export function buildSharedMarkdownCss(
  scope: string,
  mode: SharedMarkdownCssMode,
  options?: SharedMarkdownCssOptions,
): string {
  const trimmedScope = scope.trim();
  const hasDescendantScope = trimmedScope.length > 0;
  const p = hasDescendantScope ? `${trimmedScope} ` : "";
  const isShadow = mode === "shadow";
  const isDarkShadow = Boolean(options?.isDark);

  const headingColor = isShadow
    ? "var(--SmartThemeBodyColor, inherit)"
    : "var(--th-ink-primary, #2F2318)";
  const hrBg = isShadow
    ? isDarkShadow
      ? "rgba(148, 163, 184, 0.24)"
      : "var(--SmartThemeBorderColor, rgba(197, 162, 101, 0.36))"
    : "var(--th-border, rgba(197, 162, 101, 0.42))";
  const markerColor = isShadow
    ? isDarkShadow
      ? "rgba(216, 185, 134, 0.78)"
      : "rgba(138, 104, 59, 0.78)"
    : "var(--th-ink-muted, #8A7354)";
  const quoteBorder = isShadow
    ? "color-mix(in srgb, var(--SmartThemeQuoteColor, #9E3B49) 55%, transparent)"
    : "color-mix(in srgb, var(--th-accent, #9E3B49) 55%, transparent)";
  const quoteBg = isShadow
    ? isDarkShadow
      ? "rgba(148, 163, 184, 0.08)"
      : "rgba(197, 162, 101, 0.10)"
    : "var(--th-accent-soft, rgba(197, 162, 101, 0.10))";
  const inlineCodeBg = isShadow
    ? isDarkShadow
      ? "rgba(148, 163, 184, 0.14)"
      : "rgba(197, 162, 101, 0.16)"
    : "var(--th-bg-subtle, rgba(197, 162, 101, 0.16))";
  const inlineCodeBorder = isShadow
    ? isDarkShadow
      ? "rgba(148, 163, 184, 0.28)"
      : "rgba(197, 162, 101, 0.35)"
    : "var(--th-border, rgba(197, 162, 101, 0.35))";
  const codeBlockBg = isShadow
    ? isDarkShadow
      ? "rgba(17, 19, 24, 0.88)"
      : "rgba(246, 244, 239, 0.92)"
    : "var(--th-bg-elevated, rgba(255, 253, 246, 0.78))";
  const codeBlockBorder = isShadow
    ? "var(--SmartThemeBorderColor, rgba(148, 163, 184, 0.28))"
    : "var(--th-border, rgba(197, 162, 101, 0.36))";
  const codeBlockColor = isShadow
    ? "var(--SmartThemeBodyColor, inherit)"
    : "var(--th-ink-primary, #2F2318)";
  const monoFont = isShadow
    ? 'var(--font-mono, ui-monospace, SFMono-Regular, Menlo, Consolas, monospace)'
    : 'var(--th-font-mono, var(--font-mono, ui-monospace, SFMono-Regular, Menlo, Consolas, monospace))';

  const edgeMarginReset =
    hasDescendantScope && trimmedScope !== ":host"
      ? `
${trimmedScope} > :first-child { margin-top: 0; }
${trimmedScope} > :last-child { margin-bottom: 0; }`
      : "";

  return `${edgeMarginReset}
${p}.elaina-md-heading {
  margin: 0.65rem 0 0.35rem;
  font-weight: 650;
  line-height: 1.42;
  color: ${headingColor};
  letter-spacing: 0.01em;
}
${p}.elaina-md-h1 { font-size: 1.22em; }
${p}.elaina-md-h2 { font-size: 1.14em; }
${p}.elaina-md-h3 { font-size: 1.08em; }
${p}.elaina-md-h4 { font-size: 1.02em; }
${p}.elaina-md-h5 { font-size: 0.96em; opacity: 0.92; }
${p}.elaina-md-h6 { font-size: 0.92em; opacity: 0.86; }
${p}hr.elaina-md-hr,
${p}.elaina-md-hr {
  border: 0;
  height: 1px;
  margin: 0.65rem 0;
  background: ${hrBg};
}
${p}p.elaina-md-p,
${p}.elaina-md-p {
  margin: 0.38rem 0;
  line-height: 1.68;
}
${p}ul.elaina-md-list,
${p}ol.elaina-md-olist {
  margin: 0.38rem 0 0.5rem;
  padding-left: 1.4em;
  line-height: 1.66;
}
${p}ul.elaina-md-list { list-style-type: disc; }
${p}ol.elaina-md-olist { list-style-type: decimal; }
${p}.elaina-md-list > li,
${p}.elaina-md-olist > li {
  margin: 0.15rem 0;
}
${p}.elaina-md-list > li::marker,
${p}.elaina-md-olist > li::marker {
  color: ${markerColor};
}
${p}blockquote.elaina-md-blockquote,
${p}.elaina-md-blockquote {
  margin: 0.5rem 0;
  padding: 0.38rem 0.7rem;
  border-left: 3px solid ${quoteBorder};
  border-radius: 0 7px 7px 0;
  background: ${quoteBg};
  color: inherit;
}
${p}code.elaina-md-code,
${p}.elaina-md-code,
${p}code.elaina-md-inline-code,
${p}.elaina-md-inline-code {
  padding: 0.08em 0.36em;
  border-radius: 4px;
  font-family: ${monoFont};
  font-size: 0.9em;
  background: ${inlineCodeBg};
  border: 1px solid ${inlineCodeBorder};
  color: inherit;
}
${p}pre.elaina-md-codeblock {
  margin: 0.5rem 0;
  padding: 0.6rem 0.75rem;
  border-radius: 8px;
  border: 1px solid ${codeBlockBorder};
  background: ${codeBlockBg};
  color: ${codeBlockColor};
  font-family: ${monoFont};
  font-size: 0.9em;
  line-height: 1.62;
  white-space: pre-wrap;
  word-break: break-word;
  overflow-x: auto;
}
${p}pre.elaina-md-codeblock > code {
  font-family: inherit;
  background: transparent;
  border: 0;
  padding: 0;
}
${p}strong {
  font-weight: 650;
  color: ${headingColor};
}
${p}em {
  font-style: italic;
}
`;
}
