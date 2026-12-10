export const SANDBOX_CHANNEL = "elaina_sandbox_v1" as const;

export type SandboxRpcMethod =
  | "variables.batch"
  | "messages.batch"
  | "lorebook.batch"
  | "slash.exec";

export type TavernHostEventName =
  | "message_received"
  | "generation_started"
  | "generation_ended"
  | "variables_updated"
  | "lorebook_updated";

export interface SandboxSeedChatMessage {
  message_id: number;
  name: string;
  role: "user" | "assistant";
  is_user: boolean;
  message: string;
  swipe_id?: number;
  swipes?: string[];
  data: { stat_data: Record<string, unknown> };
}

export interface SandboxSeedContext {
  statData: Record<string, unknown>;
  variables: Record<string, string>;
  chatMessages: SandboxSeedChatMessage[];
  currentMessageId: number;
  lastMessageId: number;
  personaName: string;
  charData: {
    name: string;
    description: string;
    personality: string;
    scenario: string;
    first_mes: string;
    alternate_greetings?: string[];
  };
}

export interface SandboxDiagnosticsSnapshot {
  missingApis: string[];
  failedUrls: string[];
  scriptErrors: string[];
  loadedVendors: string[];
  tauriLeakDetected: boolean;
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
      seed: SandboxSeedContext;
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
      type: "elaina_iframe_height";
      height: number;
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
      type: "elaina_sandbox_rpc_request";
      requestId: string;
      method: SandboxRpcMethod;
      params: Record<string, unknown>;
    };
