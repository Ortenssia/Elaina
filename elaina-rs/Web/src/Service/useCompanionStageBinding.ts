import { useRef } from "react";
import { useToolbarRenderSync } from "../Renderer/useToolbarRenderSync";
import type {
  CompanionStageActions,
  CompanionStageModel,
  CompanionStageRefs,
} from "../UI/CompanionStage";

interface UseCompanionStageBindingParams {
  model: Omit<CompanionStageModel, "isControlsVisible">;
  actions: CompanionStageActions;
  cameraVideoRef: CompanionStageRefs["cameraVideoRef"];
  baseControlsVisible: boolean;
  isFullScreenOverlay: boolean;
}

export const useCompanionStageBinding = ({
  model,
  actions,
  cameraVideoRef,
  baseControlsVisible,
  isFullScreenOverlay,
}: UseCompanionStageBindingParams) => {
  const controlBarRef = useRef<HTMLDivElement | null>(null);
  const chatPanelRef = useRef<HTMLDivElement | null>(null);
  const cameraPreviewRef = useRef<HTMLDivElement | null>(null);
  const headerBadgesRef = useRef<HTMLDivElement | null>(null);
  const stageModel: CompanionStageModel = {
    ...model,
    isControlsVisible: baseControlsVisible || model.cameraOpen,
  };

  useToolbarRenderSync(isFullScreenOverlay);

  const refs: CompanionStageRefs = {
    cameraPreviewRef,
    cameraVideoRef,
    chatPanelRef,
    controlBarRef,
    headerBadgesRef,
  };

  return {
    actions,
    model: stageModel,
    refs,
  };
};
