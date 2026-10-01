/** Tools consume admitted JSON input; Rust owns Agent execution and app state. */
export type JsonValue = null | boolean | number | string | JsonValue[] | { [key: string]: JsonValue };
export interface CapabilityInput {
  readonly payload: JsonValue;
  readonly context: JsonValue;
}
export interface CapabilityOutput {
  payload: JsonValue;
  artifacts?: string[];
}
export type ToolHandler = (input: CapabilityInput) => CapabilityOutput | Promise<CapabilityOutput>;
export interface PluginDefinition {
  id: string;
  tools: Readonly<Record<string, ToolHandler>>;
}
export type PluginResponse =
  | { ok: true; payload: JsonValue; artifacts: string[] }
  | { ok: false; error: string };

const REQUEST_LIMIT = 64 * 1024;
const OUTPUT_LIMIT = 50 * 1024;
const isObject = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === "object" && !Array.isArray(value);

/** Validate the existing v0.1 envelope before calling a tool. No host callbacks. */
export async function invokePlugin(plugin: PluginDefinition, raw: string): Promise<PluginResponse> {
  try {
    if (!/^[a-zA-Z0-9._-]+$/.test(plugin.id) || !/[a-zA-Z0-9]/.test(plugin.id)) {
      throw new Error("Invalid plugin id");
    }
    if (Buffer.byteLength(raw, "utf8") > REQUEST_LIMIT) throw new Error("Request exceeds 64 KiB");
    const request: unknown = JSON.parse(raw);
    if (!isObject(request) || request.schema_id !== "elaina.plugin.sidecar.invoke"
      || request.schema_version !== "0.1" || request.plugin_id !== plugin.id
      || request.source_id !== `plugin.${plugin.id}`) {
      throw new Error("Unsupported envelope or mismatched plugin identity");
    }
    const capabilityId = request.capability_id;
    if (typeof capabilityId !== "string" || !capabilityId.startsWith("capability.")
      || !Object.hasOwn(plugin.tools, capabilityId)) {
      throw new Error("Unknown capability");
    }
    if (!isObject(request.input) || !isObject(request.input.payload)) {
      throw new Error("Capability input payload must be an object");
    }
    const output = await plugin.tools[capabilityId](Object.freeze({
      payload: request.input.payload as JsonValue,
      context: (request.input.context ?? null) as JsonValue,
    }));
    if (!isObject(output) || !Object.hasOwn(output, "payload")
      || (output.artifacts !== undefined && (!Array.isArray(output.artifacts)
        || output.artifacts.some((item) => typeof item !== "string")))) {
      throw new Error("Invalid capability output");
    }
    const response: PluginResponse = { ok: true, payload: output.payload, artifacts: output.artifacts ?? [] };
    // Also detects circular values/BigInt before writing any protocol bytes.
    const serialized = JSON.stringify(response);
    if (Buffer.byteLength(serialized, "utf8") > OUTPUT_LIMIT) throw new Error("Output exceeds 50 KiB");
    if (!Object.hasOwn(JSON.parse(serialized), "payload")) throw new Error("Output payload must be JSON");
    return JSON.parse(serialized) as PluginResponse;
  } catch (error) {
    // Bound even exceptions constructed from very large provider responses.
    return { ok: false, error: String(error instanceof Error ? error.message : error).slice(0, 2048) };
  }
}

/** One process receives one request at stdin EOF and emits one JSON response. */
export async function runPlugin(plugin: PluginDefinition): Promise<void> {
  let response: PluginResponse;
  try {
    const chunks: Buffer[] = [];
    let size = 0;
    for await (const chunk of process.stdin) {
      const bytes = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk);
      size += bytes.length;
      if (size > REQUEST_LIMIT) throw new Error("Request exceeds 64 KiB");
      chunks.push(bytes);
    }
    response = await invokePlugin(plugin, Buffer.concat(chunks).toString("utf8"));
  } catch (error) {
    response = { ok: false, error: String(error instanceof Error ? error.message : error).slice(0, 2048) };
  }
  // stdout is exclusively the protocol. Tool diagnostics belong on stderr.
  process.stdout.write(`${JSON.stringify(response)}\n`);
}
