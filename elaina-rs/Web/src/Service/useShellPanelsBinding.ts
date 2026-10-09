import { useEffect, useRef, useState } from "react";
import type {
  LoadingScreenActions,
  LoadingScreenModel,
} from "../UI/LoadingScreen";
import type { BootstrapStep } from "./useRuntimeBootstrap";
import type { Opening } from "./openingGenerator";

interface UseShellPanelsBindingParams {
  onQuit: () => void;
  launchMode: "prod" | "dev";
  loadingSteps: BootstrapStep[];
  loadingVisible: boolean;
  startupOpening?: Opening;
  setLoadingVisible: (visible: boolean) => void;
  showWelcomeBubble: (opening: Opening) => void;
  suppressWelcomeBubble?: boolean;
  windowReady?: boolean;
  onLoadingComplete?: () => void;
}

export const useShellPanelsBinding = ({
  onQuit,
  launchMode,
  loadingSteps,
  loadingVisible,
  startupOpening,
  setLoadingVisible,
  showWelcomeBubble,
  suppressWelcomeBubble = false,
  windowReady = true,
  onLoadingComplete,
}: UseShellPanelsBindingParams) => {
  const [pendingOpening, setPendingOpening] = useState<Opening | null>(null);
  const completed = useRef(false);
  const cancelled = useRef(false);
  const played = useRef(false);
  const welcome = useRef(showWelcomeBubble);
  welcome.current = showWelcomeBubble;
  const coreSteps = loadingSteps.filter(step => !step.background);
  const ready = coreSteps.length > 0 && coreSteps.every(step => step.status === "done");

  useEffect(() => {
    // A late opening must never interrupt a conversation begun during startup.
    if (suppressWelcomeBubble) cancelled.current = true;
    if (!pendingOpening || loadingVisible || !windowReady || !ready || cancelled.current || played.current) return;
    const timer = window.setTimeout(() => {
      played.current = true;
      welcome.current(startupOpening ?? pendingOpening);
    }, 250);
    return () => window.clearTimeout(timer);
  }, [pendingOpening, loadingVisible, windowReady, ready, suppressWelcomeBubble, startupOpening]);

  const loadingModel: LoadingScreenModel = {
    steps: loadingSteps,
    visible: loadingVisible,
    launchMode,
    opening: startupOpening,
  };
  const loadingActions: LoadingScreenActions = {
    onQuit,
    onAnimationEnd: (opening) => {
      if (completed.current) return;
      completed.current = true;
      setPendingOpening(opening);
      setLoadingVisible(false);
      onLoadingComplete?.();
    },
  };

  return {
    loading: {
      actions: loadingActions,
      model: loadingModel,
    },
  };
};
