import type {
  DialoguePlatformActions,
  DialoguePlatformModel,
} from "../UI/DialoguePlatform";
import type {
  LoadingScreenActions,
  LoadingScreenModel,
} from "../UI/LoadingScreen";
import type { BootstrapStep } from "./useRuntimeBootstrap";

interface UseShellPanelsBindingParams {
  closePlatform: () => void;
  launchMode: "prod" | "dev";
  loadingSteps: BootstrapStep[];
  loadingVisible: boolean;
  setLoadingVisible: (visible: boolean) => void;
  showPlatform: boolean;
  showWelcomeBubble: (prechosenLine?: string) => void;
}

export const useShellPanelsBinding = ({
  closePlatform,
  launchMode,
  loadingSteps,
  loadingVisible,
  setLoadingVisible,
  showPlatform,
  showWelcomeBubble,
}: UseShellPanelsBindingParams) => {
  const loadingModel: LoadingScreenModel = {
    steps: loadingSteps,
    visible: loadingVisible,
    launchMode,
  };
  const loadingActions: LoadingScreenActions = {
    onAnimationEnd: (chosenLine) => {
      setLoadingVisible(false);
      window.setTimeout(() => {
        showWelcomeBubble(chosenLine);
      }, 250);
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
