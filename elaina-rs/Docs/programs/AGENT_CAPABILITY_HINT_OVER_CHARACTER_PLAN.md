# Agent Capability Hint Above Character Plan

## Purpose

When Elaina is "thinking" (status = `"thinking"`, shown as "✦ 翻阅魔导书" in the header badge), the user currently cannot see **what** the agent is doing. The agent may invoke capabilities like web search, world artifacts, file read, coding agent sessions, etc., but there is no visual feedback. This plan adds a floating UI hint **above the character (mascot)** that surfaces the active capability's friendly name during the thinking phase.

## Architecture Context

Documents read:
- [CAPABILITY_INVENTORY.md](../reference/CAPABILITY_INVENTORY.md) — complete list of 30+ registered capabilities, their categories, sensitivities, and execution models
- [Service/README.md](../reference/architecture_layers/Service/README.md) — service layer boundary and facade rules
- [ENGINEERING_GUIDE.md](../ENGINEERING_GUIDE.md) — mandatory pre-change protocol

Code explored:
- `Web/src/UI/HeaderBadges.tsx` — status badge display; `getStatusLabel("thinking")` → `"✦ 翻阅魔导书"`
- `Web/src/UI/CompanionStage.tsx` — layout zones; `mascot` zone is where the hint should appear
- `Web/src/Service/objectRuntimeState.ts` — event→effect mapping; currently ignores agent capabilities (`role === "other"`)
- `Web/src/Service/objectEvents.ts` — `objectOperationRole()` classifies events; agent capabilities fall through to `"other"`
- `Web/src/Service/useCompanionEventBridge.ts` — event → UI state bridge; tracks `statusText`, `showSystemNotice`
- `Web/src/App.tsx` — top-level state wiring
- `crates/core/src/service/agent/capabilities.rs` — 16 agent-usable capability wrappers
- `crates/core/src/service/coding_agent/capabilities.rs` — 9 coding-agent capabilities
- `crates/core/src/interface/semantic_events.rs` — semantic event types for dialogue pipeline

## Current State

| Aspect | Status |
|---|---|
| Status badge shows generic "thinking" | ✅ Works, but no detail |
| Capability execution emits ObjectEvents | ✅ Events fire through EventBus |
| Frontend receives capability events | ❌ `objectOperationRole()` returns `"other"` → ignored |
| Capability name mapping in frontend | ❌ No mapping exists |
| UI hint above character | ❌ Not implemented |

### Data Flow (current)

```
User sends message
  → statusText = "thinking"
  → HeaderBadges: "✦ 翻阅魔导书"
  
Backend dialogue engine:
  → LLM may tool_call → dispatch capability
  → ObjectEvent emitted (source="service.agent", capability_id="capability.web_search", ...)
  → Frontend event bus receives event
  → objectOperationRole() → "other" (NOT "dialogue"/"media"/"speech"/"memory")
  → applyObjectRuntimeEvent() → { phase: "ignored" }
  → No UI state change
  
When zh_token arrives:
  → statusText = "responding"
  → HeaderBadges: "✦ 编织话语"
```

## Scope

In scope:
- Detect agent capability execution events on the frontend during the thinking phase
- Map `capability_id` to a human-readable Chinese label + emoji
- Display a floating hint above the character (mascot area) during thinking
- Auto-dismiss the hint when the agent finishes thinking
- Cover all agent-usable capabilities (16) + coding agent capabilities (9)

Out of scope:
- Internal runtime capabilities (TTS, ASR, vision, etc.) — they already have their own status labels
- Changing the HeaderBadges thinking label itself
- Backend event format changes (reuse existing `capability_id` in payloads)
- Mobile / OS Console hint display

## Affected Surfaces

| File | Change |
|---|---|
| `Web/src/Service/objectEvents.ts` | Add `"agent"` to `ObjectOperationRole`; detect agent capability events via `capability_id` |
| `Web/src/Service/objectRuntimeState.ts` | Add `activeCapabilityHint` field; track capability name/label during thinking |
| `Web/src/Service/useCompanionEventBridge.ts` | Wire capability hint state; set/clear on relevant events |
| `Web/src/UI/CompanionStage.tsx` | Pass capability hint to a new UI component positioned above mascot |
| `Web/src/UI/CapabilityHint.tsx` | **New component**: animated floating label above character |
| `Web/src/App.tsx` | Add `capabilityHint` state + pass through model |
| `Web/src/Service/useCompanionPresentation.ts` | Possibly add `capabilityHint` to presentation state |

## Constraints

- Layer boundaries: UI-only change; no backend protocol modifications needed. Existing `ObjectEvent.payload.capability_id` carries enough info.
- Protocol contracts: Reuse existing event fields — `payload.capability_id`, `payload.event`, `payload.name` from `CapabilityDescriptor`.
- Path handling: N/A (pure frontend + capability ID string matching).
- OS compatibility: N/A (React/CSS animation, all platforms identical).
- Build/run: `cargo build` for backend (if adding capability name to event payload), `npm run build` for frontend.
- Commit cadence: 3 small commits (see Implementation Direction).

## Implementation Direction

### Step 1: Add capability ID → display name mapping in frontend

Create a static mapping from `capability_id` to `{ label: string, emoji: string }` for all agent-usable and coding-agent capabilities.

**File**: `Web/src/Service/capabilityLabels.ts` (new)

```typescript
// Static mapping: capability_id → human-readable label + emoji
export const CAPABILITY_LABELS: Record<string, { label: string; emoji: string }> = {
  // Agent-usable capabilities
  "capability.world_book_search":       { label: "翻阅世界书", emoji: "📖" },
  "capability.write_world_artifact":    { label: "写入知识", emoji: "✍️" },
  "capability.list_world_artifacts":    { label: "整理知识库", emoji: "📋" },
  "capability.read_world_artifact":     { label: "读取知识", emoji: "📄" },
  "capability.search_world_artifacts":  { label: "搜索知识库", emoji: "🔍" },
  "capability.manage_todos":            { label: "管理待办", emoji: "✅" },
  "capability.web_search":              { label: "搜索网络", emoji: "🌐" },
  "capability.read_web_page":           { label: "阅读网页", emoji: "📰" },
  "capability.extract_web_links":       { label: "提取链接", emoji: "🔗" },
  "capability.clip_web_page_to_world":  { label: "剪藏网页", emoji: "✂️" },
  "capability.open_elaina_browser":     { label: "打开观测镜", emoji: "🔭" },
  "capability.close_elaina_browser":    { label: "关闭观测镜", emoji: "🚪" },
  "capability.clear_browser_page_cache":{ label: "清理缓存", emoji: "🧹" },
  "capability.read_file":               { label: "读取文件", emoji: "📁" },
  "capability.set_system_volume":       { label: "调节音量", emoji: "🔊" },
  "capability.change_avatar_skin":      { label: "更换衣装", emoji: "👗" },

  // Coding agent capabilities
  "capability.coding_agent_start_session":   { label: "启动编程会话", emoji: "🚀" },
  "capability.coding_agent_send_message":    { label: "与编程代理通信", emoji: "💬" },
  "capability.coding_agent_cancel_session":  { label: "取消编程会话", emoji: "🛑" },
  "capability.coding_agent_read_status":     { label: "查看会话状态", emoji: "📊" },
  "capability.coding_agent_read_log_tail":   { label: "查看会话日志", emoji: "📝" },
  "capability.coding_agent_collect_diff":    { label: "收集代码变更", emoji: "📦" },
  "capability.coding_agent_collect_artifacts":{ label: "收集产物", emoji: "🗂️" },
  "capability.coding_agent_approve_step":    { label: "审批操作", emoji: "✔️" },
  "capability.coding_agent_discard_session": { label: "丢弃会话", emoji: "🗑️" },
};

export function getCapabilityLabel(capabilityId: string): { label: string; emoji: string } | null {
  return CAPABILITY_LABELS[capabilityId] ?? null;
}
```

**Verification**: Run `npm run build` (frontend only), check no TS errors.
**Commit checkpoint**: verify → update this record → commit.

---

### Step 2: Detect agent capability events and surface to UI state

Update `objectEvents.ts` to classify agent capability events, and `objectRuntimeState.ts` to extract the capability hint. Wire through `useCompanionEventBridge.ts` and `App.tsx`.

**File**: `Web/src/Service/objectEvents.ts`

Add `"agent"` to `ObjectOperationRole`:
```typescript
export type ObjectOperationRole = "dialogue" | "media" | "speech" | "memory" | "renderer" | "agent" | "other";
```

Add detection: when `capability_id` starts with `"capability."` and is NOT one of the already-handled internal ones (`speech_recognition`, `speech_synthesis`, `vision_analysis`, `desktop_capture`, `camera_capture`, `renderer_resource`, `interactive_voice`, `world_book_search`), classify as `"agent"`.

**File**: `Web/src/Service/objectRuntimeState.ts`

Add to `ObjectRuntimeState`:
```typescript
// Track all active capability operations during this thinking cycle
activeCapabilityOps: Set<string>; // set of capability IDs currently in-flight
```

Add to `ObjectRuntimeEffect`:
```typescript
// A capability lifecycle event (started → bubble spawned; terminal → bubble dismissed)
capabilityEvent?: {
  phase: "started" | "finished" | "failed" | "cancelled";
  capabilityId: string;
  label: string;
  emoji: string;
};
```

In `applyObjectRuntimeEvent`:
- When `role === "agent"` and phase is `"started"`: extract `capability_id` from payload, look up label, emit `capabilityEvent: { phase: "started", ... }`, add to `activeCapabilityOps`
- When `role === "agent"` and phase is terminal: emit `capabilityEvent: { phase: "finished"/"failed"/"cancelled", ... }`, remove from `activeCapabilityOps`
- When dialogue/media starts (thinking begins): emit `capabilityEvent: { phase: "finished", ... }` for all still-active ops (cleanup stale state)
- When dialogue produces first text (status → "responding"): emit cleanup for all active ops

**File**: `Web/src/Service/useCompanionEventBridge.ts`

In `trackObjectEvent`, handle `capabilityEvent` from effect:
```typescript
if (effect.capabilityEvent) {
  const { phase, capabilityId, label, emoji } = effect.capabilityEvent;
  if (phase === "started") {
    addCapabilityBubble(capabilityId, label, emoji);
  } else {
    dismissCapabilityBubble(capabilityId);
  }
}
```

Add `addCapabilityBubble` and `dismissCapabilityBubble` to `CompanionEventBridgeOptions`.

**File**: `Web/src/App.tsx`

Add `activeCapabilityBubbles` state (`Map<string, ActiveBubble>`) via `useState`, plus `addCapabilityBubble` / `dismissCapabilityBubble` callbacks. Pass bubbles map to `CompanionStage` model and callbacks to event bridge options.

**Verification**: 
- `npm run build` — no TS errors
- Manual: send a message that triggers web search (e.g., "帮我搜索一下最新的新闻"), observe console logs that show capability events being classified as `"agent"` with correct labels
**Commit checkpoint**: verify → update this record → commit.

---

### Step 3: Add independent CapabilityBubble UI emerging from around the character

Instead of a single static label above the mascot, capability hints appear as **independent bubbles that emerge from around the character** — giving a "魔女施法" (witch casting spells) visual feel. Each bubble represents a distinct capability invocation, with its own entrance/exit animation and random offset angle.

**Design rationale**:
- Bubbles "pop out" from the character's vicinity, reinforcing the idea that Elaina is actively using her magical tools
- Independent bubbles let multiple concurrent capabilities coexist without fighting for one slot
- Random angular scatter + slight scale variation makes each appearance feel organic, not mechanical
- Matches the existing glass-morphism aesthetic and the "翻阅魔导书" magic-book theme

**File**: `Web/src/UI/CapabilityBubble.tsx` (new)

A single bubble component. Multiple instances are managed by a parent container.

```tsx
interface CapabilityBubbleProps {
  id: string;
  label: string;
  emoji: string;
  color: string;       // category-based color accent (e.g. web→blue, system→amber, world→purple)
  angle: number;        // radians, randomized on creation
  distance: number;     // px from character center, randomized 80-160
  onDismiss: (id: string) => void;
}
```

Each bubble:
- Appears with a **scale-up + fade-in** animation (`animate-scaleUp`, 300ms)
- Renders as a small glass-morphism pill: emoji + short label text
- Has a color accent border matching capability category
- Positioned via absolute positioning at `(angle, distance)` from the mascot center
- Shows a subtle **floating animation** (`animate-magicFloat`) while visible
- Dismisses with a **fade-out + shrink** animation (250ms), then calls `onDismiss`
- Minimum display time: 800ms (avoids flicker for sub-second capabilities)
- After terminal event or dialogue response begins: auto-dismiss after a short grace period (500ms)
- `pointer-events-none` — does not interfere with mascot interaction

Color accents by category:
```
web       → cyan/blue   border-[#67e8f9]
world     → purple      border-[var(--elaina-purple-glow)]
system    → amber       border-[var(--elaina-gold)]
coding    → green       border-[#34d399]
knowledge → indigo      border-[#818cf8]
renderer  → pink        border-[#f9a8d4]
```

**File**: `Web/src/UI/CapabilityBubbleContainer.tsx` (new)

Manages the lifecycle of multiple bubbles. Receives capability events and spawns/dismisses bubbles accordingly.

```tsx
interface ActiveBubble {
  id: string;
  capabilityId: string;
  label: string;
  emoji: string;
  angle: number;     // randomly assigned at spawn
  distance: number;  // randomly assigned at spawn
  spawnedAt: number; // Date.now()
}

interface CapabilityBubbleContainerProps {
  activeCapabilities: Map<string, ActiveBubble>; // capability_id → bubble
  visible: boolean;  // false when not thinking or mascotOnlyCapture
}
```

Behavior:
- When a new capability starts → spawn a bubble at a random angle (avoiding overlap with existing bubbles via simple sector check or hash-based scatter)
- When a capability finishes (terminal event) → mark bubble for dismissal → animate out → remove
- When `visible` becomes `false` → dismiss all bubbles simultaneously
- Uses a predefined angle scatter pattern (e.g., 8 sectors: top-left, top, top-right, right, etc.) to distribute bubbles evenly
- Max 6 visible bubbles; if exceeded, replace the oldest one

**File**: `Web/src/UI/CompanionStage.tsx`

Place `CapabilityBubbleContainer` inside the `mascot` `DraggableWrapper`, positioned as an overlay on top of `MascotCanvas`:
```tsx
<DraggableWrapper id="mascot" ...>
  <div className="relative w-full h-full">
    <CapabilityBubbleContainer
      activeCapabilities={model.activeCapabilityBubbles}
      visible={model.statusText === "thinking" && !mascotOnlyCapture}
    />
    <MascotCanvas ... />
  </div>
</DraggableWrapper>
```

Update `CompanionStageModel`:
```typescript
// Replace single capabilityHint with multi-bubble map
activeCapabilityBubbles: Map<string, { capabilityId: string; label: string; emoji: string; spawnedAt: number }>;
```

**State management** (in `App.tsx` or `useCompanionPresentation`):

Replace the single `capabilityHint` state with a `Map<string, ActiveBubble>`:
```typescript
const [activeCapabilityBubbles, setActiveCapabilityBubbles] = useState<Map<string, ActiveBubble>>(new Map());
```

On capability started event: add bubble entry. On capability finished/cancelled: remove bubble entry after animation delay. On status transitions away from "thinking": clear all after grace period.

**Verification**:
- `npm run build` — no TS errors
- Manual: trigger a single capability → verify one bubble appears near the character with entrance animation
- Manual: trigger rapid multi-capability dialogue → verify multiple bubbles appear at different angles, don't overlap
- Manual: wait for response text → verify bubbles dismiss with exit animation before status changes to "responding"
- Visual: bubbles should stay within the mascot bounding box, not overlap with speech bubble or control bar
**Commit checkpoint**: verify → update this record → commit.

## Verification Plan

Static checks:
```text
cd elaina-rs/Web && npm run build
cd elaina-rs && cargo check
```

Runtime verification:
| Scenario | Expected behavior |
|---|---|
| Send message triggering web search | 🌐 bubble emerges from character's side with entrance animation |
| Send message triggering world artifact read | 📄 bubble pops out at a different angle from 🌐 |
| Two capabilities in one turn | Two bubbles at different angles, non-overlapping |
| Send normal chat message (no capability) | No bubbles; only "✦ 翻阅魔导书" in header |
| Capability finishes → response text flows | Bubble fades out with exit animation; status → "responding" |
| Rapid sequential capabilities | Bubbles appear and disappear independently; no flicker (min 800ms display) |
| 7+ concurrent capabilities | Max 6 visible; oldest replaced |
| Layout edit mode | Bubbles hidden; drag handles work normally |
| mascotOnlyCapture mode (desktop vision) | Bubbles hidden (same as header badges) |
| User drags/resizes mascot | Bubbles move with mascot since they're inside the wrapper |

## Rollback / Risks

- **Risk**: Capability events from backend may not carry `capability_id` in a consistent format. **Mitigation**: Step 2 includes console-log verification before UI work.
- **Risk**: Some capability invocations may be too fast to display (sub-100ms). **Mitigation**: Minimum display duration of 800ms per bubble; the bubble persists briefly even after the capability finishes, then fades out.
- **Risk**: Multiple bubbles may visually overlap if angles collide. **Mitigation**: Use sector-based scatter (divide 360° into sectors, assign each new bubble to the least-occupied sector) or simple hash-based offset so they spread naturally.
- **Risk**: Bubbles may overflow the mascot bounding box at extreme angles. **Mitigation**: Clamp `distance` to keep bubbles within the mascot wrapper's visible area; use a wrapper with `overflow-visible` but constrain the spawn radius.
- **Rollback**: Revert the 3 commits. No backend changes, no data migration.

## Result Record

### Step 1: capabilityLabels.ts
- **Changed**: Created `Web/src/Service/capabilityLabels.ts` — 25 capability entries with label, emoji, category, and color helpers.
- **Verified**: `npx tsc --noEmit` — no errors.
- **Problems encountered**: None.
- **Remaining risks**: None for this step.
- **Commit**: capabilityLabels.ts added.

### Step 2: Event detection + state wiring
- **Changed**: 
  - `objectEvents.ts` — added `"agent"` role; classify `capability.*` events (excluding internal runtime ones)
  - `objectRuntimeState.ts` — added `activeCapabilityOps` tracking, `capabilityEvent` and `clearAllCapabilityBubbles` effects; agent event → label lookup
  - `useCompanionEventBridge.ts` — added `addCapabilityBubble`, `dismissCapabilityBubble`, `clearAllCapabilityBubbles` callbacks; handle `capabilityEvent` / `clearAllCapabilityBubbles` in trackObjectEvent
  - `App.tsx` — added `activeCapabilityBubbles` Map state, add/dismiss/clear callbacks with sector scatter, max-6 cap, staggered dismiss; wired to event bridge and stage binding
  - `useCompanionStageBinding.ts` — accept and pass through `activeCapabilityBubbles`
  - `CompanionStage.tsx` — added `activeCapabilityBubbles` to Model interface
- **Verified**: `npx tsc --noEmit` — no errors.
- **Problems encountered**: None.
- **Remaining risks**: Actual capability event shapes from backend need runtime verification.
- **Commit**: objectEvents, objectRuntimeState, useCompanionEventBridge, App, useCompanionStageBinding, CompanionStage updated.

### Step 3: CapabilityBubble UI
- **Changed**:
  - `CapabilityBubble.tsx` (new) — individual glass-morphism bubble: polar-coordinate positioning, `animate-scaleUp` entrance, `animate-magicFloat` while visible, category-colored border, minimum 800ms display
  - `CapabilityBubbleContainer.tsx` (new) — lifecycle manager: tracks active + dismissing bubbles, renders overlay inside mascot wrapper
  - `CompanionStage.tsx` — wired `CapabilityBubbleContainer` inside mascot `DraggableWrapper`, visible when `statusText === "thinking"` and not `mascotOnlyCapture`
  - `App.tsx` — updated to use `CapabilityBubbleData` type from shared module
  - `useCompanionStageBinding.ts` — updated type to match `CapabilityBubbleData`
- **Verified**: `npx tsc --noEmit` — no errors.
- **Problems encountered**: Type mismatch between inline ActiveBubble and CapabilityBubbleData; resolved by sharing the type from CapabilityBubble.
- **Remaining risks**: Runtime positioning accuracy within mascot bounding box; polar coordinates assume center-based layout.
- **Commit**: CapabilityBubble, CapabilityBubbleContainer created; CompanionStage, App, useCompanionStageBinding updated.
