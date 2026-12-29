/**
 * Shared in-stage portal container helpers for Theater overlays, modals,
 * popovers, tooltips, and session script viewports.
 *
 * Mounting portals inside `[data-theater-portal-root]` (which lives inside
 * `.theater-stage-root`) guarantees every portaled surface inherits the active
 * `--th-*` and `--card-*` theme tokens and `data-stage-theme` / `data-adaptive-dark`
 * attributes automatically without leaking parchment onto Modern/Dark surfaces.
 */

export const THEATER_PORTAL_ROOT_ATTR = "data-theater-portal-root";

export function getTheaterPortalContainer(): HTMLElement {
  if (typeof document === "undefined") {
    return null as unknown as HTMLElement;
  }
  return (
    document.querySelector<HTMLElement>(`[${THEATER_PORTAL_ROOT_ATTR}]`) ??
    document.body
  );
}
