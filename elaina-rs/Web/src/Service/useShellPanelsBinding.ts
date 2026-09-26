import type {
  DialoguePlatformActions,
  DialoguePlatformModel,
} from "../UI/DialoguePlatform";
import type {
  LoadingScreenActions,
  LoadingScreenModel,
} from "../UI/LoadingScreen";
import type { BootstrapStep } from "./useRuntimeBootstrap";
import type { Opening } from "./openingGenerator";

interface UseShellPanelsBindingParams {
  closePlatform: () => void;
  onQuit: () => void;
  launchMode: "prod" | "dev";
  loadingSteps: BootstrapStep[];
  loadingVisible: boolean;
  setLoadingVisible: (visible: boolean) => void;
  showPlatform: boolean;
  showWelcomeBubble: (opening: Opening) => void;
  suppressWelcomeBubble?: boolean;
  onLoadingComplete?: () => void;
}

export const useShellPanelsBinding = ({
  closePlatform,
  onQuit,
  launchMode,
  loadingSteps,
  loadingVisible,
  setLoadingVisible,
  showPlatform,
  showWelcomeBubble,
  suppressWelcomeBubble = false,
  onLoadingComplete,
}: UseShellPanelsBindingParams) => {
  const loadingModel: LoadingScreenModel = {
    steps: loadingSteps,
    visible: loadingVisible,
    launchMode,
  };
  const loadingActions: LoadingScreenActions = {
    onQuit,
    onAnimationEnd: (opening) => {
      setLoadingVisible(false);
      onLoadingComplete?.();
      if (!suppressWelcomeBubble) {
        window.setTimeout(() => {
          showWelcomeBubble(opening);
        }, 250);
      }
    },
  };

  const hash = window.location.hash.replace(/^#/, "");
  const windowTarget = hash || new URLSearchParams(window.location.search).get("window") || "main";

  const platformModel: DialoguePlatformModel = {
    show: showPlatform || windowTarget === "platform",
  };
  const platformActions: DialoguePlatformActions = {
    onClose: closePlatform,
  };

  return {
    loading: {
      actions: loadingActions,
      model: loadingModel,
    },
    platform: {
      actions: platformActions,
      model: platformModel,
    },
  };
};
