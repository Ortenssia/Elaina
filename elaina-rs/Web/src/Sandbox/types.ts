import type { CardAccentPalette, TheaterStageSurfaceTheme } from "./themeTokens";

export const SANDBOX_CHANNEL = "elaina_sandbox_v1" as const;

export type SandboxRpcMethod =
  | "variables.batch"
  | "messages.batch"
  | "lorebook.batch"
  | "slash.exec"
  | "generate.raw"
  | "preset.update"
  | "preset.load"
  | "regex.update";

export type TavernHostEventName =
  | "message_received"
  | "generation_started"
  | "generation_ended"
  | "variables_updated"
  | "lorebook_updated";

export interface SandboxSeedChatMessage {
  message_id: number;
  name: string;
  role: "user" | "assistant" | "system";
  is_user: boolean;
  message: string;
  mes?: string;
  is_hidden?: boolean;
  hidden?: boolean;
  swipe_id?: number;
  swipes?: string[];
  data: { stat_data: Record<string, unknown> };
}

export interface SandboxLocalGalleryMap {
  cardId: string;
  byRelPath: Record<string, string>;
  byFileName: Record<string, string>;
}

export interface SandboxQuickReplyEntry {
  label: string;
  message: string;
  title?: string;
  preventAutoExecute?: boolean;
}

export interface SandboxQuickReplySet {
  name: string;
  entries: SandboxQuickReplyEntry[];
}

export interface SandboxPromptInjectionRecord {
  id: string;
  content: string;
  position?: string;
  depth?: number;
  role?: string;
  should_scan?: boolean;
  ephemeral?: boolean;
}

export interface SandboxSeedContext {
  sessionId?: string | null;
  statData: Record<string, unknown>;
  previousStatData?: Record<string, unknown>;
  variables: Record<string, string>;
  globalVars?: Record<string, string>;
  charVars?: Record<string, unknown>;
  chatMessages: SandboxSeedChatMessage[];
  currentMessageId: number;
  lastMessageId: number;
  personaName: string;
  personaAvatarPath?: string;
  charAvatarPath?: string;
  stageTheme?: TheaterStageSurfaceTheme;
  cardAccent?: CardAccentPalette | null;
  charWorldbookNames?: {
    primary: string | null;
    additional: string[];
  };
  worldbookNames?: string[];
  globalWorldbookNames?: string[];
  memoryTables?: unknown;
  quickReplySets?: SandboxQuickReplySet[];
  charData: {
    name: string;
    description: string;
    personality: string;
    scenario: string;
    first_mes: string;
    alternate_greetings?: string[];
  };
  activePreset?: {
    id: string;
    name: string;
    prompts: Array<{
      id: string;
      identifier: string;
      name: string;
      role: string;
      content: string;
      enabled: boolean;
      marker?: boolean;
      injection_position?: number;
      injection_depth?: number;
      injection_order?: number;
    }>;
  };
  presetNames?: string[];
  tavernRegexes?: Array<{
    id: string;
    script_name: string;
    find_regex: string;
    replace_string: string;
    enabled: boolean;
    disabled?: boolean;
    markdown_only?: boolean;
    prompt_only?: boolean;
    placement?: Array<string | number>;
    min_depth?: number | null;
    max_depth?: number | null;
    trim_strings?: string[];
    substitute_regex?: number;
  }>;
  lorebookEntries?: Array<{
    book: string;
    name: string;
    content: string;
  }>;
  localGallery?: SandboxLocalGalleryMap | null;
}

export interface SandboxDiagnosticsSnapshot {
  missingApis: string[];
  failedUrls: string[];
  scriptErrors: string[];
  loadedVendors: string[];
  tauriLeakDetected: boolean;
}

export interface SandboxSessionHydrationCapability {
  hasDomObserver: boolean;
  hasRenderListener: boolean;
  injectedStyleCount: number;
}

export interface SandboxOverlayRect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export interface SandboxSessionOverlayState {
  hasVisibleUi: boolean;
  fullViewport: boolean;
  dragging?: boolean;
  rects: SandboxOverlayRect[];
}

export interface SandboxHealthReport {
  phase: "early" | "settled";
  textLen: number;
  visibleElements: number;
  rootHeight: number;
  scriptErrorCount: number;
  missingApiCount: number;
  failedUrlCount: number;
  emptyRender: boolean;
  oversized: boolean;
}

export type HostToSandboxMessage =
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_sandbox_mount";
      html: string;
      seed: SandboxSeedContext;
      proxyAvailable: boolean;
      vendorBasePath: string;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_sandbox_patch_state";
      seed: Partial<SandboxSeedContext>;
      partial?: boolean;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_sandbox_rpc_response";
      requestId: string;
      ok: boolean;
      result?: unknown;
      error?: string;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_sandbox_host_event";
      eventName: TavernHostEventName | string;
      payload?: unknown;
      args?: unknown[];
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_sandbox_peer_message";
      payload: unknown;
    }
  | {
      /**
       * Iframe-local slice currently visible inside the host scroll containers. The iframe is
       * auto-sized to its content, so full-screen `position: fixed` overlays are pinned to this
       * slice instead of spanning (and centering within) the whole iframe height.
       */
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_sandbox_visible_viewport";
      top: number;
      height: number;
      stageHeight?: number;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_sandbox_edit_action";
      action: "undo" | "redo" | "cut" | "copy" | "paste" | "selectAll";
      text?: string;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_sandbox_prompt_ready_request";
      requestId: string;
      payload: {
        chat: Array<Record<string, unknown>>;
        dryRun?: boolean;
      };
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_session_hydrate_request";
      requestId: string;
      fragments: Record<string, string>;
      messageId?: number;
    };

export type SandboxToHostMessage =
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_sandbox_ready";
      tauriLeakDetected: boolean;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_sandbox_scripts_ready";
      sessionHydrationCapability?: SandboxSessionHydrationCapability;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_iframe_height";
      height: number;
      contentInsetRight?: number;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_sandbox_diagnostics";
      diagnostics: SandboxDiagnosticsSnapshot;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_sandbox_health";
      health: SandboxHealthReport;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_sandbox_custom_event";
      eventName: string;
      payload?: unknown;
      args?: unknown[];
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_sandbox_peer_message";
      payload: unknown;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_th_update_vars";
      statData: Record<string, unknown>;
      merge: boolean;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_th_set_message";
      messageId: number;
      message: string;
      swipeId?: number;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_th_create_messages";
      messages: Array<{ role: "user" | "assistant"; message: string }>;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_th_trigger_slash";
      command: string;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_th_notice";
      message: string;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_th_script_buttons";
      scriptId: string;
      scriptName: string;
      buttons: Array<{ name: string; visible: boolean }>;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_sandbox_contextmenu";
      clientX: number;
      clientY: number;
      editable: boolean;
      readOnly: boolean;
      hasSelection: boolean;
      selectedText: string;
      imageSrc?: string;
      imageAlt?: string;
      linkHref?: string;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_sandbox_open_lightbox";
      url: string;
      alt?: string;
      gallery?: Array<{ url: string; alt?: string }>;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_sandbox_rpc_request";
      requestId: string;
      method: SandboxRpcMethod;
      params: Record<string, unknown>;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_sandbox_prompt_ready_response";
      requestId: string;
      chat: Array<Record<string, unknown>>;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_prompt_injections_updated";
      sessionId?: string | null;
      widgetId: string;
      injections: SandboxPromptInjectionRecord[];
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_session_injected_styles";
      styles: string[];
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_session_hydrate_response";
      requestId: string;
      fragments: Record<string, string>;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_session_hydration_capability";
      capability: SandboxSessionHydrationCapability;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_session_overlay_state";
      overlay: SandboxSessionOverlayState;
    };
