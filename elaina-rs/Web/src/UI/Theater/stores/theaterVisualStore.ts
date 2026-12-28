import { useLayoutEffect } from "react";
import type React from "react";
import type {
  TheaterCardGalleryScan,
  TheaterDrawingConfig,
  TheaterGenerateCgOptions,
} from "../../../Service/theaterApi";
import type { CardGalleryItem } from "../cardGallery";
import type { CompatibleDrawingProviderEntry } from "../hooks/useTheaterDrawingController";
import type { TheaterCgStudioModal } from "../overlays/TheaterCgStudioModal";
import type { TheaterGalleryDownloadProgress } from "../overlays/TheaterGalleryModal";
import { createTheaterStore, createTheaterStoreHook } from "./createTheaterStore";

type GlobalImagePrimaryConfig = React.ComponentProps<
  typeof TheaterCgStudioModal
>["globalImagePrimary"];

export interface TheaterLightboxState {
  items: CardGalleryItem[];
  index: number;
}

const DEFAULT_DRAWING_CONFIG: TheaterDrawingConfig = {
  provider: null,
  model: null,
  size: "1536x1024",
  quality: "auto",
  stylePrefix: "",
  promptTemplate: "natural_prose",
  customDistillPrompt: "",
  negativePrompt: "",
  comfyWorkflowId: null,
  chatu8PresetId: null,
  chatu8ImageCount: 3,
  distillPromptWithLlm: true,
  useCardReference: true,
  useVisualContinuity: true,
  visualDnaMap: {},
  distillProvider: null,
  distillModel: null,
  autoBackdrop: false,
  autoCg: false,
};

export interface TheaterVisualState {
  // CG Studio & Drawing state
  cgStudioOpen: boolean;
  cgOverlayPath: string | null;
  drawingDraft: TheaterDrawingConfig;
  compatibleDrawingProviders: CompatibleDrawingProviderEntry[];
  globalImagePrimary?: GlobalImagePrimaryConfig;
  cgPromptDraft: string;
  cgPromptUsedLlm: boolean;
  cgPromptWarning: string | null;
  cgDraftingPrompt: boolean;
  cgGenerating: boolean;
  savingDrawingCfg: boolean;
  extractingVisualDna: boolean;
  inlinePlanning: boolean;
  inlineRenderingAll: boolean;
  inlineIllustrationCount: number;
  inlinePendingCount: number;
  // Gallery & Lightbox state
  galleryOpen: boolean;
  cardGalleryItems: CardGalleryItem[];
  localGalleryScan: TheaterCardGalleryScan | null;
  loadingLocalGallery: boolean;
  galleryAutoCacheOn: boolean;
  galleryDownloadProgress: TheaterGalleryDownloadProgress | null;
  lightboxState: TheaterLightboxState | null;
}

export interface TheaterVisualHandlers {
  setCgStudioOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setCgOverlayPath: React.Dispatch<React.SetStateAction<string | null>>;
  setDrawingDraft: React.Dispatch<React.SetStateAction<TheaterDrawingConfig>>;
  setCgPromptDraft: React.Dispatch<React.SetStateAction<string>>;
  onDraftCgPrompt: (
    explicitTurnId?: string,
    overrides?: {
      promptTemplate?: string;
      stylePrefix?: string;
      customDistillPrompt?: string;
    },
  ) => Promise<void>;
  onSaveDrawingConfig: (silent?: boolean) => Promise<void>;
  onExtractVisualDna?: () => Promise<void>;
  onGenerateCg: (opts?: TheaterGenerateCgOptions) => Promise<void>;
  onPlanInlineIllustrations?: (opts?: {
    presetId?: string;
    imageCount?: number;
    userRequirement?: string;
  }) => Promise<void>;
  onRenderAllInlineIllustrations?: () => Promise<void>;
  setGalleryOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setLocalGalleryScan: React.Dispatch<React.SetStateAction<TheaterCardGalleryScan | null>>;
  setGalleryAutoCacheOn: React.Dispatch<React.SetStateAction<boolean>>;
  galleryDownloadCancelRef: React.MutableRefObject<boolean>;
  onDownloadGalleryUrls: (urls: string[], showToast?: boolean) => Promise<void>;
  onRefreshLocalGallery: (cardId?: string | null) => Promise<void>;
  setLightboxState: React.Dispatch<React.SetStateAction<TheaterLightboxState | null>>;
}

const NOOP_ASYNC = async () => {};
const NOOP_VOID = () => {};
const FALLBACK_CANCEL_REF: React.MutableRefObject<boolean> = { current: false };

const DEFAULT_HANDLERS: TheaterVisualHandlers = {
  setCgStudioOpen: NOOP_VOID,
  setCgOverlayPath: NOOP_VOID,
  setDrawingDraft: NOOP_VOID,
  setCgPromptDraft: NOOP_VOID,
  onDraftCgPrompt: NOOP_ASYNC,
  onSaveDrawingConfig: NOOP_ASYNC,
  onExtractVisualDna: NOOP_ASYNC,
  onGenerateCg: NOOP_ASYNC,
  onPlanInlineIllustrations: NOOP_ASYNC,
  onRenderAllInlineIllustrations: NOOP_ASYNC,
  setGalleryOpen: NOOP_VOID,
  setLocalGalleryScan: NOOP_VOID,
  setGalleryAutoCacheOn: NOOP_VOID,
  galleryDownloadCancelRef: FALLBACK_CANCEL_REF,
  onDownloadGalleryUrls: NOOP_ASYNC,
  onRefreshLocalGallery: NOOP_ASYNC,
  setLightboxState: NOOP_VOID,
};

let boundHandlers: TheaterVisualHandlers = DEFAULT_HANDLERS;

function createInitialVisualState(): TheaterVisualState {
  return {
    cgStudioOpen: false,
    cgOverlayPath: null,
    drawingDraft: { ...DEFAULT_DRAWING_CONFIG, visualDnaMap: {} },
    compatibleDrawingProviders: [],
    globalImagePrimary: undefined,
    cgPromptDraft: "",
    cgPromptUsedLlm: false,
    cgPromptWarning: null,
    cgDraftingPrompt: false,
    cgGenerating: false,
    savingDrawingCfg: false,
    extractingVisualDna: false,
    inlinePlanning: false,
    inlineRenderingAll: false,
    inlineIllustrationCount: 0,
    inlinePendingCount: 0,
    galleryOpen: false,
    cardGalleryItems: [],
    localGalleryScan: null,
    loadingLocalGallery: false,
    galleryAutoCacheOn: false,
    galleryDownloadProgress: null,
    lightboxState: null,
  };
}

const baseStore = createTheaterStore<TheaterVisualState>(createInitialVisualState);

export const theaterVisualStore = {
  ...baseStore,

  bindHandlers(handlers: TheaterVisualHandlers): void {
    boundHandlers = handlers;
  },

  getHandlers(): TheaterVisualHandlers {
    return boundHandlers;
  },

  reset(): void {
    boundHandlers = DEFAULT_HANDLERS;
    baseStore.reset();
  },
};

export const useTheaterVisualStore = createTheaterStoreHook(baseStore);

export function useSyncTheaterVisualBridge(
  projection: TheaterVisualState,
  handlers: TheaterVisualHandlers,
): void {
  useLayoutEffect(() => {
    theaterVisualStore.bindHandlers(handlers);
  });
  useLayoutEffect(() => {
    theaterVisualStore.setState(projection);
  }, [
    projection.cgStudioOpen,
    projection.cgOverlayPath,
    projection.drawingDraft,
    projection.compatibleDrawingProviders,
    projection.globalImagePrimary,
    projection.cgPromptDraft,
    projection.cgPromptUsedLlm,
    projection.cgPromptWarning,
    projection.cgDraftingPrompt,
    projection.cgGenerating,
    projection.savingDrawingCfg,
    projection.extractingVisualDna,
    projection.inlinePlanning,
    projection.inlineRenderingAll,
    projection.inlineIllustrationCount,
    projection.inlinePendingCount,
    projection.galleryOpen,
    projection.cardGalleryItems,
    projection.localGalleryScan,
    projection.loadingLocalGallery,
    projection.galleryAutoCacheOn,
    projection.galleryDownloadProgress,
    projection.lightboxState,
  ]);
}
