import { useEffect, useState } from "react";

/**
 * Returns true when running inside the standalone Android/mobile Theater runtime
 * (`window.__ELAINA_MOBILE__ === true`, `?mobile=1`, or Android User-Agent).
 */
export function isTheaterMobileRuntime(): boolean {
  if (typeof window === "undefined") return false;
  if ((window as unknown as { __ELAINA_MOBILE__?: boolean }).__ELAINA_MOBILE__ === true) {
    return true;
  }
  try {
    const params = new URLSearchParams(window.location.search);
    if (params.get("mobile") === "1") return true;
  } catch {
    // ignore malformed URL
  }
  if (typeof navigator !== "undefined" && /Android/i.test(navigator.userAgent)) {
    return true;
  }
  return false;
}

/**
 * Reactive media-query hook tracking narrow/compact viewports (`<= 768px`).
 */
export function useIsCompactViewport(): boolean {
  const [compact, setCompact] = useState<boolean>(() => {
    if (typeof window === "undefined") return false;
    return window.innerWidth <= 768;
  });

  useEffect(() => {
    if (typeof window === "undefined") return;
    if (typeof window.matchMedia === "function") {
      const mql = window.matchMedia("(max-width: 768px)");
      const update = () => setCompact(mql.matches);
      update();
      if (typeof mql.addEventListener === "function") {
        mql.addEventListener("change", update);
        return () => mql.removeEventListener("change", update);
      }
      mql.addListener(update);
      return () => mql.removeListener(update);
    }
    const onResize = () => setCompact(window.innerWidth <= 768);
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  return compact;
}
