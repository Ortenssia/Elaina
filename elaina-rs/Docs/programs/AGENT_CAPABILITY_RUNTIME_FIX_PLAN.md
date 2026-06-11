# Agent Capability Runtime Fix Plan

## Purpose

Fix three linked bugs discovered during live testing of the capability-bubble feature:

1. **UI bubbles never appear** — Agent capability execution produces no `ObjectEvent` the frontend can detect
2. **Web search returns text without TTS** — `web_search()` is called directly (bypassing both the agent tool mechanism and TTS pipeline)
3. **System volume doesn't change** — The default agent profile blocks `set_system_volume` from the LLM's tool list; the LLM fabricates a response

All three share the same root: agent capabilities are not governed through a unified runtime dispatch path that emits lifecycle events.

## Architecture Context

Documents read:
- [ENGINEERING_GUIDE.md](../ENGINEERING_GUIDE.md) — mandatory pre-change protocol, no hard-coded paths, plan before code
- [CAPABILITY_INVENTORY.md](../reference/CAPABILITY_INVENTORY.md) — 16 agent-usable + 9 coding-agent capabilities; agent-usable ones must be in profile allowlist
- [AGENT_CAPABILITY_HINT_OVER_CHARACTER_PLAN.md](../programs/AGENT_CAPABILITY_HINT_OVER_CHARACTER_PLAN.md) — frontend bubble infrastructure already deployed and waiting for backend events

## Current Diagnosis (Confirmed)

| # | Symptom | Root Cause | File:Line |
|---|---|---|---|
| 1 | No bubbles | `AppRuntime::dispatch_authorized()` calls `capability.execute()` but emits zero `ObjectEvent` for capability lifecycle | `runtime/mod.rs:557-576` |
| 1 | No bubbles | `web_search()` is called directly in dialogue service, bypassing runtime entirely | `service.rs:513` |
| 2 | No TTS for web search | Web search result is injected into prompt context; LLM generates a plain-text reply without `【JA】/【ZH】` format needed by `parse_bilingual` | `service.rs:513-521` |
| 3 | Volume doesn't change | Default profile (in 2 places) only allows `world_book_search` + `speech_synthesis`; `set_system_volume` is not visible to the LLM → LLM fabricates response | `agent_profile.rs:146-148`, `service.rs:551-554` |

**Evidence strength**: High for all three. Code paths confirmed by reading.

## Scope

In scope:
- Expand default `AgentProfile.allowed_capabilities` to include all 16 agent-usable capabilities
- Emit `ObjectEvent` for capability lifecycle (started/finished/failed) from `AppRuntime::dispatch_authorized`
- Remove direct `web_search()` call from dialogue service; let the LLM invoke it via tool_call
- Ensure agent-tool path responses flow through the same TTS pipeline as normal dialogue

Out of scope:
- Coding-agent capabilities (remain `agent_usable: false`, not in default profile)
- UI changes (the frontend CapabilityBubble infrastructure is already deployed)
- Non-Windows volume implementation (already correct via wpctl/pactl/amixer)
- Mobile / OS Console capability event handling

## Affected Surfaces

| File | Change | Why |
|---|---|---|
| `crates/core/src/runtime/agent_profile.rs:146-148` | Expand `allowed_capabilities` in `ensure_default_profile()` | Profile persisted to disk |
| `crates/core/src/service/dialogue/service.rs:551-554` | Expand inline fallback `allowed_capabilities` | Fallback when profile store absent |
| `crates/core/src/runtime/mod.rs:557-576` | Emit `ObjectEvent` before/after `capability.execute()` | Frontend bubble source |
| `crates/core/src/service/dialogue/service.rs:511-521` | Remove direct `web_search()` call + search keyword logic | Let LLM use the tool instead |
| `crates/core/src/service/dialogue/service.rs:614-670` | Ensure agent-tool path reply goes through the full TTS/voice pipeline | Fix missing TTS |

## Constraints

- Layer boundaries: All changes in `runtime/` and `service/dialogue/` — no infra or UI changes
- Protocol contracts: `ObjectEvent` must follow the existing schema (`capability_id` in payload, `status: started/delta/finished/failed`)
- Path handling: No new path logic
- OS compatibility: The `set_system_volume` PowerShell implementation is correct for Windows; the profile fix just makes it callable
- Build/run: `cargo build` + real app launch with capability-triggering dialogue
- Backward compatibility: Existing `agent_profiles.json` files with the old 2-capability list need to be migrated or the user needs to reset to defaults

## Implementation Direction

### Step 1: Expand default agent profile allowed_capabilities

Add all 16 agent-usable capabilities to BOTH places that define the default profile.

**File 1**: `crates/core/src/runtime/agent_profile.rs:146-148`

Replace the two-entry `allowed_capabilities` with the full list:
```rust
allowed_capabilities: vec![
    "capability.world_book_search".into(),
    "capability.write_world_artifact".into(),
    "capability.list_world_artifacts".into(),
    "capability.read_world_artifact".into(),
    "capability.search_world_artifacts".into(),
    "capability.manage_todos".into(),
    "capability.web_search".into(),
    "capability.read_web_page".into(),
    "capability.extract_web_links".into(),
    "capability.clip_web_page_to_world".into(),
    "capability.open_elaina_browser".into(),
    "capability.close_elaina_browser".into(),
    "capability.clear_browser_page_cache".into(),
    "capability.read_file".into(),
    "capability.set_system_volume".into(),
    "capability.change_avatar_skin".into(),
    "capability.speech_synthesis".into(),
],
```

**File 2**: `crates/core/src/service/dialogue/service.rs:551-554`

Same change — the inline fallback in `reply_bilingual_stream()`.

**Note on migration**: Users with an existing `Config/agent_profiles.json` will keep their old profile until they delete the file and restart (triggers `ensure_default_profile`). This is acceptable — the migration path is documented.

**Verification**: `cargo build` — compiles. Check test at `agent_profile.rs:229` — existing tests still pass.
**Commit checkpoint**: verify → update this record → commit.

---

### Step 2: Emit ObjectEvent for capability lifecycle in AppRuntime

In `dispatch_authorized()`, wrap the `capability.execute()` call with ObjectEvent emissions.

**File**: `crates/core/src/runtime/mod.rs:557-576`

Before `capability.execute()`:
```rust
// Emit lifecycle: started
self.event_bus.emit_object(
    ObjectEvent::new(
        crate::interface::new_protocol_id("evt_cap"),
        "runtime.elaina",
        EventKind::OutputDelta,
    )
    .with_target(command.target.clone())
    .with_status(OperationStatus::Started)
    .with_correlation(command.correlation_id.clone().unwrap_or_default())
    .with_payload(serde_json::json!({
        "capability_id": target_id,
        "event": "capability_started",
    })),
);
```

After `capability.execute().await?`:
```rust
// Emit lifecycle: finished
let status = if result.is_ok() {
    OperationStatus::Finished
} else {
    OperationStatus::Failed
};
self.event_bus.emit_object(
    ObjectEvent::new(...)
    .with_status(status)
    .with_payload(serde_json::json!({
        "capability_id": target_id,
        "event": if result.is_ok() { "capability_finished" } else { "capability_failed" },
    })),
);
```

The started event goes before `capability.execute()`. The finished/failed event goes after — wrapping the execute call with the result. The `capability_id` in the payload is what the frontend's `objectOperationRole()` uses to classify as `"agent"`.

**Verification**: `cargo build` — compiles. Check that existing runtime tests still pass (`cargo test -p elaina-core runtime::tests`).
**Commit checkpoint**: verify → update this record → commit.

---

### Step 3: Remove web_search direct-call shortcut, let LLM invoke it

Delete the keyword-based direct `web_search()` call in the dialogue service. The LLM will use the `web_search` tool via normal `tool_call` → `dispatch_capability_via_runtime()` → now-emits ObjectEvents → frontend shows bubble.

**File**: `crates/core/src/service/dialogue/service.rs`

Remove lines 486-521 (the `has_search_intent` block that calls `web_search()` directly and injects results into `final_audio_context`).

The `search_keywords` list and the direct call are the only things to remove. The `tool_keywords` detection still triggers the agent-tool path; `has_tool_intent` still goes into the `if has_tool_intent` branch which builds tools and runs `run_agent_chat_with_tools_and_route`.

After removal, the flow becomes:
1. User says "查一下Rust最新版本" → `has_tool_intent = true` (matches "查一下")
2. Enters agent-tool path → builds tools (now includes `web_search` thanks to Step 1)
3. LLM sees `web_search` tool → calls it → `dispatch_capability_via_runtime` → runtime emits events → bubble appears
4. LLM gets web search result as tool result → generates final response
5. Response goes through bilingual parser and TTS pipeline

**Verification**: `cargo build` — compiles. The `tool_keywords` includes "查一下", "搜索" etc. so these queries still route to agent-tool path.
**Commit checkpoint**: verify → update this record → commit.

---

### Step 4: Ensure agent-tool path response flows through TTS pipeline

The agent-tool path (lines 579-670 in service.rs) already has TTS wiring: it calls `parse_bilingual`, `validate_and_rewrite_voice_text`, `emit_semantic_events`, etc. But the LLM's final response after tool calls might be in English or a plain-text format that `parse_bilingual` can't extract JA/ZH from.

The fix: after `parse_bilingual` returns, if the `voice_text` is empty or not speakable, derive voice text from the full content (for non-bilingual responses).

**File**: `crates/core/src/service/dialogue/service.rs:614-618`

After `parse_bilingual(content, &config.companion.tts_speech_language)`:
```rust
// Fallback: if parse_bilingual produced no speakable voice text
// (e.g., LLM returned a plain-text English answer from web search),
// use the raw content as voice text so TTS still works.
if reply.voice_text.trim().is_empty() || reply.voice_text == reply.zh_text {
    // No bilingual markers detected — use full response
    reply.voice_text = content.trim().to_string();
}
```

**Verification**: `cargo build` — compiles. Runtime: send "查一下Rust最新版本", verify the spoken response has audio.
**Commit checkpoint**: verify → update this record → commit.

---

## Verification Plan

Static checks:
```text
cd elaina-rs && cargo build
cd elaina-rs && cargo test -p elaina-core
cd elaina-rs/Web && npm run build
```

Runtime verification:
| Scenario | Expected behavior |
|---|---|
| "帮我搜索一下今天的新闻" | 🌐 bubble appears during thinking, TTS speaks the result |
| "把音量调到50%" | 🔊 bubble appears, system volume actually changes |
| "帮我写一条笔记" | ✍️ bubble appears, todo.md is actually written |
| "换一身衣服" | 👗 bubble appears, avatar skin actually changes |
| Normal chat (no capability) | No bubbles, normal TTS |

For each capability: verify that the actual side effect occurred (not just the LLM saying it did).

## Rollback / Risks

- **Risk**: Tool-call round-trips add latency. Web search currently returns in ~3s; with LLM tool_call it becomes: LLM thinks → calls tool → gets result → LLM generates response. **Mitigation**: The `MAX_ITERATIONS` is already set to 3; first-round tool calls are typical.
- **Risk**: Removing the web search shortcut changes prompt composition. The search result was previously injected as `[网络搜索结果]` context. Now it will be a `tool` role message in the conversation. **Mitigation**: This is actually cleaner — the LLM sees the raw result as a proper tool response.
- **Risk**: Existing `agent_profiles.json` files won't auto-update. Users need to delete the file or manually update. **Mitigation**: Document in release notes. The profile store has proper migration merge logic.
- **Rollback**: Revert the 4 commits. No data migration needed (only config/profile changes).

## Result Record

### Step 1: Profile whitelist expansion
- **Changed**: `agent_profile.rs:146-163` + `service.rs:551-567` — allowed_capabilities from 2 to 17 entries
- **Verified**: `cargo build` ok, `cargo test -p elaina-core --lib` — 389 passed
- **Commit**: Pending.

### Step 2: Runtime event emission
- **Changed**: `runtime/mod.rs:562-612` — wrapped `capability.execute()` with ObjectEvent emissions: `capability_started` before, `capability_finished` on Ok, `capability_failed` on Err. Events carry `capability_id` in payload → frontend `objectOperationRole()` classifies as `"agent"` → bubbles appear.
- **Verified**: `cargo build` ok, `cargo test -p elaina-core --lib` — 389 passed
- **Commit**: Pending.

### Step 3: Remove web_search shortcut
- **Changed**: `service.rs:482-532` — removed direct `web_search()` call and `search_keywords` list. Web search now happens through LLM tool_call → `dispatch_capability_via_runtime` → Runtime ObjectEvent → frontend bubble.
- **Verified**: `cargo build` ok, `cargo test -p elaina-core --lib` — 389 passed
- **Commit**: Pending.

### Step 4: TTS fallback
- **Changed**: `service.rs:593-601` — added voice_text fallback: when `parse_bilingual` produces empty voice_text (plain-text tool-call response without bilingual markers), use raw content as voice_text so TTS still works.
- **Verified**: `cargo build` ok, `cargo test -p elaina-core --lib` — 389 passed
- **Commit**: Pending.
