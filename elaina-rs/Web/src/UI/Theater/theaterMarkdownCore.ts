/**
 * Pure leaf helpers shared across Theater Markdown / rich-text rendering and
 * Shadow-DOM-aware text selection.
 *
 * Re-exports the canonical single-source-of-truth Markdown normalizers from
 * `./renderers/theaterDisplayRegex` (zero duplicated logic) and exposes
 * open-Shadow-DOM selection lookup for context menus & glosses.
 */

export {
  normalizeBoundedBoldWhitespace,
  normalizePlainProseAtxHeadings,
} from "./renderers/theaterDisplayRegex";

interface ShadowRootWithSelection extends ShadowRoot {
  getSelection?: () => Selection | null;
}

/**
 * Reads the currently selected text inside Theater, transparently falling back to
 * walking open Shadow DOM roots (e.g. `TheaterLightShadowWidget`) when the selection
 * lives inside a shadow tree and `window.getSelection()` returns an empty string.
 */
export function getActiveTheaterSelectionText(container?: ParentNode | null): string {
  if (typeof window === "undefined") return "";
  try {
    const lightText = window.getSelection?.()?.toString().trim() ?? "";
    if (lightText) return lightText;
  } catch {
    // Ignore host selection errors in restricted WebViews
  }

  const root: ParentNode | null =
    container ??
    (typeof document !== "undefined"
      ? document.querySelector(".theater-stage-root") ?? document
      : null);
  if (!root) return "";

  const visited = new WeakSet<Node>();
  const stack: ParentNode[] = [root];

  while (stack.length > 0) {
    const current = stack.pop();
    if (!current) continue;
    let elements: NodeListOf<Element>;
    try {
      elements = current.querySelectorAll("*");
    } catch {
      continue;
    }
    for (let i = 0; i < elements.length; i += 1) {
      const sr = elements[i].shadowRoot as ShadowRootWithSelection | null;
      if (!sr || visited.has(sr)) continue;
      visited.add(sr);
      try {
        const text = sr.getSelection?.()?.toString().trim() ?? "";
        if (text) return text;
      } catch {
        // Non-Chromium engines without `shadowRoot.getSelection` are ignored cleanly
      }
      stack.push(sr);
    }
  }

  return "";
}
