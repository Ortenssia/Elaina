import type { MutableRefObject } from "react";
import type {
  TheaterCharacterCard,
  TheaterPreset,
  TheaterSession,
  TheaterStateSnapshot,
  TheaterWorldbook,
} from "../../../Service/theaterApi";

export type CodexSection =
  | "presets"
  | "worldbooks"
  | "regex"
  | "models"
  | "personas"
  | "typography"
  | "updates"
  | "inspector";

export interface TheaterCodexWorldbookJump {
  nonce: number;
  worldbookKey?: string;
  entryId?: string;
  entryName?: string;
}

export interface TheaterCodexViewProps {
  /** When embedded inside SettingsPanel (`星相仪`), runs standalone without requiring an active Theater session. */
  embeddedInSettings?: boolean;
  snapshot?: TheaterStateSnapshot | null;
  onSnapshotChange?: (
    updater: (prev: TheaterStateSnapshot | null) => TheaterStateSnapshot | null,
  ) => void;
  activeSession?: TheaterSession | null;
  activeCard?: TheaterCharacterCard | null;
  onRefreshState?: () => Promise<void>;
  onSessionUpdated?: (session: TheaterSession) => void;
  onClose?: () => void;
  initialSection?: CodexSection;
  initialPresetSubTab?: "basic" | "tuning" | "spreset" | "regex";
  initialWorldbookSeed?: { id: number; name: string; content: string } | null;
  initialWorldbookJump?: TheaterCodexWorldbookJump | null;
  initialModelTarget?: { provider: string; model: string } | null;
}

export interface CodexUiTokens {
  cardBg: string;
  inputCls: string;
  selectTone: "parchment" | "auto";
  proseTextareaCls: string;
  btnPrimary: string;
  btnInk: string;
  checkCls: string;
}

export interface CodexDirtyReporter {
  dirty: boolean;
  label: string;
}

export interface CodexSharedTabProps {
  ui: CodexUiTokens;
  isDarkCodex: boolean;
  busy: boolean;
  setBusy: (busy: boolean) => void;
  setNotice: (msg: string | null) => void;
  showFlash: (msg: string) => void;
  reloadAll: () => Promise<void>;
  onReportDirty?: (state: CodexDirtyReporter) => void;
}

export interface CodexHydrationBridge {
  hydratingPresetId: string | null;
  hydratingWbId: string | null;
  hydrateSlimPreset: (presetId: string) => void;
  hydrateSlimWorldbook: (worldbookId: string) => void;
  mergeHydratedPresetIntoSnapshot: (normalized: TheaterPreset) => void;
  mergeHydratedWorldbookIntoSnapshot: (normalized: TheaterWorldbook) => void;
  isCodexMountedRef: MutableRefObject<boolean>;
}

export interface CodexSessionContextProps {
  activeSession: TheaterSession | null;
  activeCard: TheaterCharacterCard | null;
  onSessionUpdated?: (session: TheaterSession) => void;
}
