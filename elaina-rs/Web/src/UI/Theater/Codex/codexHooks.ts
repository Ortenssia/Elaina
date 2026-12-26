import { useCallback, useEffect, useMemo, useRef, useState, type RefObject } from "react";
import {
  theaterApi,
  type TheaterPreset,
  type TheaterStateSnapshot,
  type TheaterWorldbook,
} from "../../../Service/theaterApi";
import type { CodexHydrationBridge } from "./codexTypes";

export function useIsDarkCodex(
  codexRootRef: RefObject<HTMLDivElement | null>,
  embeddedInSettings: boolean,
  sectionKey: string,
): boolean {
  const [isDarkCodex, setIsDarkCodex] = useState<boolean>(() => {
    if (embeddedInSettings || typeof document === "undefined") return false;
    return (
      document.body.dataset.theaterStageTheme === "nocturne" ||
      document.body.dataset.theaterStageDark === "1"
    );
  });

  useEffect(() => {
    if (embeddedInSettings || typeof document === "undefined") {
      setIsDarkCodex(false);
      return;
    }
    const detectDarkCodex = (): boolean => {
      const stageRoot = codexRootRef.current?.closest(".theater-stage-root") as HTMLElement | null;
      if (stageRoot) {
        if (stageRoot.dataset.stageTheme === "nocturne") return true;
        return stageRoot.dataset.modernChrome === "1" && stageRoot.dataset.adaptiveDark === "1";
      }
      return (
        document.body.dataset.theaterStageTheme === "nocturne" ||
        document.body.dataset.theaterStageDark === "1"
      );
    };
    const sync = () => setIsDarkCodex(detectDarkCodex());
    sync();
    if (typeof MutationObserver === "undefined") return;
    const obs = new MutationObserver(sync);
    const stageRoot = codexRootRef.current?.closest(".theater-stage-root");
    if (stageRoot) {
      obs.observe(stageRoot, {
        attributes: true,
        attributeFilter: ["data-stage-theme", "data-modern-chrome", "data-adaptive-dark"],
      });
    }
    obs.observe(document.body, {
      attributes: true,
      attributeFilter: ["data-theater-stage-theme", "data-theater-stage-dark"],
    });
    return () => obs.disconnect();
  }, [codexRootRef, embeddedInSettings, sectionKey]);

  return isDarkCodex;
}

interface UseCodexHydrationOptions {
  snapshot: TheaterStateSnapshot | null;
  externalSnapshot?: TheaterStateSnapshot | null;
  setLocalSnapshot: React.Dispatch<React.SetStateAction<TheaterStateSnapshot | null>>;
  onSnapshotChange?: (
    updater: (prev: TheaterStateSnapshot | null) => TheaterStateSnapshot | null,
  ) => void;
  setNotice: (msg: string | null) => void;
}

export function useCodexHydration({
  snapshot,
  externalSnapshot,
  setLocalSnapshot,
  onSnapshotChange,
  setNotice,
}: UseCodexHydrationOptions): {
  presets: TheaterPreset[];
  worldbooks: TheaterWorldbook[];
  hydration: CodexHydrationBridge;
} {
  const [hydratedPresetsById, setHydratedPresetsById] = useState<Record<string, TheaterPreset>>({});
  const [hydratedWorldbooksById, setHydratedWorldbooksById] = useState<
    Record<string, TheaterWorldbook>
  >({});
  const [hydratingPresetId, setHydratingPresetId] = useState<string | null>(null);
  const [hydratingWbId, setHydratingWbId] = useState<string | null>(null);
  const presetHydratingIdsRef = useRef<Set<string>>(new Set());
  const worldbookHydratingIdsRef = useRef<Set<string>>(new Set());
  const isCodexMountedRef = useRef(true);

  useEffect(() => {
    isCodexMountedRef.current = true;
    return () => {
      isCodexMountedRef.current = false;
    };
  }, []);

  const presets = useMemo(
    () =>
      (snapshot?.presets ?? []).map((p) => {
        if (!p.slim) return p;
        const hydrated = hydratedPresetsById[p.id];
        if (hydrated && !hydrated.slim && (!p.updatedAt || hydrated.updatedAt === p.updatedAt)) {
          return hydrated;
        }
        return p;
      }),
    [snapshot?.presets, hydratedPresetsById],
  );

  const worldbooks = useMemo(
    () =>
      (snapshot?.worldbooks ?? []).map((wb) => {
        if (!wb.slim) return wb;
        const hydrated = hydratedWorldbooksById[wb.id];
        if (hydrated && !hydrated.slim && (!wb.updatedAt || hydrated.updatedAt === wb.updatedAt)) {
          return hydrated;
        }
        return wb;
      }),
    [snapshot?.worldbooks, hydratedWorldbooksById],
  );

  const mergeHydratedPresetIntoSnapshot = useCallback(
    (normalized: TheaterPreset) => {
      setHydratedPresetsById((prev) => ({ ...prev, [normalized.id]: normalized }));
      const applyUpdate = (prev: TheaterStateSnapshot | null): TheaterStateSnapshot | null => {
        if (!prev?.presets) return prev;
        const idx = prev.presets.findIndex((p) => p.id === normalized.id);
        if (idx < 0) return prev;
        const nextPresets = prev.presets.slice();
        nextPresets[idx] = normalized;
        return { ...prev, presets: nextPresets };
      };
      if (!externalSnapshot) {
        setLocalSnapshot(applyUpdate);
      }
      onSnapshotChange?.(applyUpdate);
    },
    [externalSnapshot, onSnapshotChange, setLocalSnapshot],
  );

  const mergeHydratedWorldbookIntoSnapshot = useCallback(
    (normalized: TheaterWorldbook) => {
      setHydratedWorldbooksById((prev) => ({ ...prev, [normalized.id]: normalized }));
      const applyUpdate = (prev: TheaterStateSnapshot | null): TheaterStateSnapshot | null => {
        if (!prev?.worldbooks) return prev;
        const idx = prev.worldbooks.findIndex((w) => w.id === normalized.id);
        if (idx < 0) return prev;
        const nextWorldbooks = prev.worldbooks.slice();
        nextWorldbooks[idx] = normalized;
        return { ...prev, worldbooks: nextWorldbooks };
      };
      if (!externalSnapshot) {
        setLocalSnapshot(applyUpdate);
      }
      onSnapshotChange?.(applyUpdate);
    },
    [externalSnapshot, onSnapshotChange, setLocalSnapshot],
  );

  const hydrateSlimPreset = useCallback(
    (presetId: string) => {
      if (!presetId || presetHydratingIdsRef.current.has(presetId)) return;
      presetHydratingIdsRef.current.add(presetId);
      setHydratingPresetId(presetId);
      theaterApi
        .getPreset(presetId)
        .then((fullPreset) => {
          if (!isCodexMountedRef.current) return;
          const normalized: TheaterPreset = {
            ...fullPreset,
            slim: false,
            promptCount: fullPreset.promptCount ?? fullPreset.prompts?.length ?? 0,
            regexCount: fullPreset.regexCount ?? fullPreset.regexScripts?.length ?? 0,
            helperScriptCount:
              fullPreset.helperScriptCount ?? fullPreset.tavernHelperScripts?.length ?? 0,
          };
          mergeHydratedPresetIntoSnapshot(normalized);
        })
        .catch((err) => {
          if (isCodexMountedRef.current) {
            setNotice(`按需加载预设详情失败：${String(err)}`);
          }
        })
        .finally(() => {
          presetHydratingIdsRef.current.delete(presetId);
          if (isCodexMountedRef.current) {
            setHydratingPresetId((prev) => (prev === presetId ? null : prev));
          }
        });
    },
    [mergeHydratedPresetIntoSnapshot, setNotice],
  );

  const hydrateSlimWorldbook = useCallback(
    (worldbookId: string) => {
      if (!worldbookId || worldbookHydratingIdsRef.current.has(worldbookId)) return;
      worldbookHydratingIdsRef.current.add(worldbookId);
      setHydratingWbId(worldbookId);
      theaterApi
        .getWorldbook(worldbookId)
        .then((fullWb) => {
          if (!isCodexMountedRef.current) return;
          const normalized: TheaterWorldbook = {
            ...fullWb,
            slim: false,
            entryCount: fullWb.entryCount ?? fullWb.entries?.length ?? 0,
          };
          mergeHydratedWorldbookIntoSnapshot(normalized);
        })
        .catch((err) => {
          if (isCodexMountedRef.current) {
            setNotice(`按需加载世界书详情失败：${String(err)}`);
          }
        })
        .finally(() => {
          worldbookHydratingIdsRef.current.delete(worldbookId);
          if (isCodexMountedRef.current) {
            setHydratingWbId((prev) => (prev === worldbookId ? null : prev));
          }
        });
    },
    [mergeHydratedWorldbookIntoSnapshot, setNotice],
  );

  const hydration = useMemo<CodexHydrationBridge>(
    () => ({
      hydratingPresetId,
      hydratingWbId,
      hydrateSlimPreset,
      hydrateSlimWorldbook,
      mergeHydratedPresetIntoSnapshot,
      mergeHydratedWorldbookIntoSnapshot,
      isCodexMountedRef,
    }),
    [
      hydratingPresetId,
      hydratingWbId,
      hydrateSlimPreset,
      hydrateSlimWorldbook,
      mergeHydratedPresetIntoSnapshot,
      mergeHydratedWorldbookIntoSnapshot,
    ],
  );

  return { presets, worldbooks, hydration };
}
