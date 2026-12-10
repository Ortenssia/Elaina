import {
  SANDBOX_CHANNEL,
  type HostToSandboxMessage,
  type SandboxRpcMethod,
  type SandboxToHostMessage,
} from "./types";

type DistributiveOmit<T, K extends PropertyKey> = T extends unknown ? Omit<T, K> : never;
export type SandboxToHostPayload = DistributiveOmit<SandboxToHostMessage, "channel" | "instanceId">;

interface PendingRpc {
  resolve: (value: unknown) => void;
  reject: (reason?: unknown) => void;
  timer: number;
}

export class SandboxRpcClient {
  readonly instanceId: string;
  private readonly parentOrigin: string;
  private readonly pending = new Map<string, PendingRpc>();
  private seq = 0;

  constructor(instanceId: string, parentOrigin: string) {
    this.instanceId = instanceId;
    this.parentOrigin = parentOrigin;
  }

  post(payload: SandboxToHostPayload): void {
    try {
      const target = this.parentOrigin && this.parentOrigin !== "null" ? this.parentOrigin : "*";
      window.parent.postMessage(
        {
          ...payload,
          channel: SANDBOX_CHANNEL,
          instanceId: this.instanceId,
        } as SandboxToHostMessage,
        target,
      );
    } catch {
      // Ignore postMessage failures during iframe teardown
    }
  }

  request<T = unknown>(
    method: SandboxRpcMethod,
    params: Record<string, unknown>,
    timeoutMs = 10_000,
  ): Promise<T> {
    const requestId = `${this.instanceId}_rpc_${++this.seq}`;
    return new Promise<T>((resolve, reject) => {
      const timer = window.setTimeout(() => {
        this.pending.delete(requestId);
        reject(new Error(`Sandbox RPC '${method}' timed out after ${timeoutMs}ms`));
      }, timeoutMs);

      this.pending.set(requestId, {
        resolve: resolve as (value: unknown) => void,
        reject,
        timer,
      });
      this.post({
        type: "elaina_sandbox_rpc_request",
        requestId,
        method,
        params,
      });
    });
  }

  listen(handler: (message: HostToSandboxMessage) => void): () => void {
    const onMessage = (event: MessageEvent) => {
      if (event.source !== window.parent) return;
      if (this.parentOrigin && this.parentOrigin !== "null" && event.origin !== this.parentOrigin) {
        return;
      }
      const data = event.data as Partial<HostToSandboxMessage> | null;
      if (!data || typeof data !== "object") return;
      if (data.channel !== SANDBOX_CHANNEL) return;
      if (data.instanceId !== this.instanceId) return;
      if (data.type === "elaina_sandbox_rpc_response" && typeof data.requestId === "string") {
        const entry = this.pending.get(data.requestId);
        if (entry) {
          this.pending.delete(data.requestId);
          window.clearTimeout(entry.timer);
          if (data.ok) {
            entry.resolve(data.result);
          } else {
            entry.reject(new Error(data.error || "Sandbox RPC failed"));
          }
        }
        return;
      }
      handler(data as HostToSandboxMessage);
    };
    window.addEventListener("message", onMessage);
    return () => {
      window.removeEventListener("message", onMessage);
      for (const entry of this.pending.values()) {
        window.clearTimeout(entry.timer);
      }
      this.pending.clear();
    };
  }
}
