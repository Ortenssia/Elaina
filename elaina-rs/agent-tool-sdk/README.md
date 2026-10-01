# TypeScript Agent tools

This SDK adds tools to Elaina's existing Rust Agent loop. It does not run a
second Agent backend or own companion state, memory, scheduling, or grants.
There are no runtime npm dependencies. Node.js 20 or later is required.

## Build and try the example

Run from the repository root:

```sh
npm --prefix elaina-rs/agent-tool-sdk ci
npm --prefix elaina-rs/agent-tool-sdk test
```

To install the example, create `Plugins/text_stats/` and copy these files from
this directory:

- `dist/` to `Plugins/text_stats/dist/` (preserve its subdirectories).
- `package.json` to `Plugins/text_stats/package.json` (declares ES modules).
- `manifest.example.json` to `Plugins/text_stats/manifest.json`.

Restart Elaina to scan the installation. The example remains outside `Plugins/`
until explicitly installed. It is never added to the default Agent profile.
Use Agent profile settings to allow `capability.ts_text_stats`, and security
grant settings to grant that capability to the chosen `agent.*` principal.
The manifest's `permissions` declares intent; it does not create a grant.
The Rust host forces Node-backed capabilities to be dangerous and grant-gated,
even if their manifests declare weaker metadata.

If Node is not on the application's PATH, set `ELAINA_PLUGIN_NODE` to the Node
executable in the local `.env`. Do not set it to a shell command or include
arguments. Missing Node produces an explicit unsupported error at invocation.

## Write a tool

Use `runPlugin` with a stable plugin id and a map of complete `capability.*` ids.
See [the example](./examples/text-stats.ts). Supply corresponding descriptors
and permission declarations in the manifest. Use capability ids whose suffixes
contain only letters, digits, underscores, or hyphens for model tool names.
Compile `.ts` files and set `runtime_impl` to the resulting `.js`, `.mjs`, or
`.cjs` file relative to the plugin directory. Compiled files and dependencies
must be included in the installation. No Rust change is needed for a new tool.

The runtime sends one JSON envelope at stdin EOF:

```json
{
  "schema_id": "elaina.plugin.sidecar.invoke",
  "schema_version": "0.1",
  "plugin_id": "text_stats",
  "source_id": "plugin.text_stats",
  "capability_id": "capability.ts_text_stats",
  "input": { "payload": { "text": "Hello" }, "context": {} }
}
```

The SDK validates protocol and plugin identity before calling the handler. It
returns `{ "ok": true, "payload": ..., "artifacts": [] }` or
`{ "ok": false, "error": "..." }`. Reserve stdout for that single response;
use `console.error` for diagnostics. The Rust host enforces a five-second
deadline across stdin writes, process execution, and both output pipes. Requests
are limited to 64 KiB; stdout and stderr are independently limited to 50 KiB.
Timeout, failed I/O, and dropped invocation futures terminate the owned process.
Each invocation gets a fresh process; tools should not rely on in-process state.

The existing path is:

```text
manifest -> ObjectRegistry -> AgentProfile -> dispatch_capability
         -> AppRuntime admission/grants/audit -> Node tool -> result
```

Installing plugin code permits it to run with the application's OS privileges
after runtime admission. Process groups/jobs manage lifetime; they are not a
filesystem or network sandbox. Review installed code and use explicit grants.
The SDK offers no callback for modifying authoritative Elaina state. State
changes must be expressed through separately governed Rust capability contracts.
Full MCP transport, persistent Node services, and TS Agent orchestration are
outside this first tool-extension slice.
