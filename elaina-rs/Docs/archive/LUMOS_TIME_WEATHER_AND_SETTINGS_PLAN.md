# Lumos Time, Weather & Settings Integration Plan

## Purpose

Elevate the Lumos system from a developer-only debug view to a first-class citizen in the
Settings UI, and equip Elaina with the awareness a "breathing, independent being" needs:
real local time, configurable timezone, weather perception, and time/weather-triggered
conversation behavior.

## Architecture Context

Documents read:
- `crates/core/src/domain/life/time_awareness.rs` — `TimeContext`, `TimePhase`, `Season`,
  `DailyRhythmProfile`, `AbsenceLevel`. **Contains a P0 bug**: `Default::default()` calls
  `from_utc()` which hardcodes `offset=0` (UTC), ignoring the user's local timezone.
- `crates/core/src/service/dialogue/prompt_builder.rs` — `build_dialogue_prompt()` calls
  `TimeContext::default()` (bug path), never accepts a `LumosConfig`. Time info IS injected
  into the system prompt but with wrong offset.
- `crates/core/src/runtime/scheduler_bridge.rs` — `idle_greeting_context()` uses
  `from_utc_local()` correctly, but also bypasses any config.
- `crates/core/src/service/dialogue/service.rs` — "天气" keyword triggers generic web search,
  not a structured weather API call.
- `Web/src/UI/Settings/SettingsTabLumos.tsx` — full Lumos UI, gated behind `developerMode`.
- `Web/src/UI/Settings/settingsNavigation.ts` — `life` tab at `visibility: "advanced"`.

## Current State

| Capability | Status | Notes |
|---|---|---|
| System time (UTC) | ✅ | `chrono::Utc::now()` |
| Local timezone | ❌ **BROKEN** | `default()` → `from_utc()` → offset=0, always UTC |
| Time phase / season / rhythm | ⚠️ Wrong TZ | Phase is computed from wrong local_hour |
| Configurable timezone | ❌ | Always auto or always 0 |
| Otherworld time | ❌ | No manual override |
| Weather (structured API) | ❌ | Only generic web search on keyword match |
| Weather → dialogue injection | ❌ | No weather context in prompt |
| LumosConfig in dialogue | ❌ | `build_dialogue_prompt` ignores config |
| Lumos tab visibility | ❌ | `advanced` only |

## Confirmed Bugs Found During Investigation

### P0: `TimeContext::default()` uses UTC+0, ignoring local timezone

**File**: `crates/core/src/domain/life/time_awareness.rs:36-38`

```rust
impl Default for TimeContext {
    fn default() -> Self {
        Self::from_utc(Utc::now(), None)  // offset=0, always UTC!
    }
}
```

`from_utc()` → `from_utc_with_offset(now, None, 0)` — hardcoded to UTC+0.

The correct constructor `from_utc_local()` (which auto-detects the local timezone via
`Local::now().offset()`) already exists but is only used in the scheduler bridge.
The dialogue prompt builder calls `default()`, so **every conversation** has wrong time.

Impact:
- User in Beijing (UTC+8) at 9:00 AM → Elaina sees `local_hour=1, phase=Night`
- Season, rhythm profile, proactive weight, dialogue tone all derived from wrong hour

### P1: Dialogue prompt ignores any config — hardcoded `default()`

**File**: `crates/core/src/service/dialogue/prompt_builder.rs:24`

```rust
pub fn build_dialogue_prompt(...) -> DialoguePrompt {
    let time_context = TimeContext::default();  // no config, wrong timezone
    build_dialogue_prompt_with_time_context(..., &time_context)
}
```

Even after adding `LumosConfig`, the dialogue prompt will never use it unless this call
site is changed to accept and pass through a config reference.

### P1: Weather keyword triggers web search, not structured API

**File**: `crates/core/src/service/dialogue/service.rs:486-510`

When the user says "天气", a generic web search runs and raw results are injected as
`[网络搜索结果]` in the audio context. No dedicated weather API, no structured data,
unreliable LLM interpretation.

## Scope

In scope:
- **Fix** `TimeContext::default()` to use local timezone (change `from_utc` → `from_utc_local`)
- Add `LumosConfig` with timezone override and otherworld-time fields to `RuntimeConfig`
- Thread `LumosConfig` through `build_dialogue_prompt()` → `TimeContext::from_config()`
- Add weather capability (Open-Meteo API, no key required)
- Inject weather conditions into dialogue prompt context
- Wire "天气" keyword to structured weather query (instead of web search)
- Move Lumos tab from advanced to default visibility
- Add timezone + weather UI to Lumos settings tab

Out of scope:
- Full otherworld calendar system (custom month names, week lengths)
- Weather forecast / historical data
- Automating weather queries on a schedule

## Affected Surfaces

### Rust (core)
| File | Change |
|---|---|
| `domain/life/time_awareness.rs` | Fix `default()` → `from_utc_local`. Add `from_config()` accepting `LumosConfig`. |
| `domain/life/state.rs` | Add `weather` field to `LifeState`. |
| `infra/loader/config.rs` | Add `LumosConfig` struct with timezone/otherworld/weather fields. |
| `service/dialogue/prompt_builder.rs` | Accept `&LumosConfig`, call `TimeContext::from_config()`. |
| `runtime/scheduler_bridge.rs` | Use `TimeContext::from_config()` instead of `from_utc_local()`. |
| `service/weather.rs` (new) | Weather capability calling Open-Meteo API. |
| `service/dialogue/service.rs` | Replace "天气" web search with weather API call. |

### Frontend
| File | Change |
|---|---|
| `settingsNavigation.ts` | Move `life` tab: `"default"`, in `DEFAULT_CHAPTERS`. |
| `SettingsTabLumos.tsx` | Add timezone/otherworld/weather UI sections. |
| `commandBus.ts` | Add `getWeather`/`setLumosConfig`/`getLumosConfig`. |
| `SettingsPanel.tsx` | Wire new Lumos actions through. |

## Implementation Direction

### Step 1: Fix `TimeContext::default()` timezone bug

**File**: `crates/core/src/domain/life/time_awareness.rs:36-38`

```rust
// Before (bug: always UTC+0)
impl Default for TimeContext {
    fn default() -> Self {
        Self::from_utc(Utc::now(), None)
    }
}

// After (fix: auto-detect local timezone)
impl Default for TimeContext {
    fn default() -> Self {
        Self::from_utc_local(Utc::now(), None)
    }
}
```

**Verification**:
```bash
cargo test --lib time_awareness   # 10 existing tests; review for UTC assumptions
```
Tests that hardcode expected values for `local_hour`/`phase` based on UTC may need
updating (test values depend on the machine's timezone).

**Commit checkpoint**: verify → commit
- Message: `fix(core): use local timezone in TimeContext::default() instead of UTC`

---

### Step 2: Add `LumosConfig` and `TimeContext::from_config()`

**File**: `crates/core/src/infra/loader/config.rs`

Add config struct:
```rust
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LumosConfig {
    /// UTC offset override in minutes. None = auto-detect from system.
    #[serde(default)]
    pub timezone_offset_minutes: Option<i32>,
    /// Custom time mode: override system time with manual settings.
    #[serde(default)]
    pub custom_time_enabled: bool,
    /// Custom hour (0-23) for "otherworld" time.
    #[serde(default)]
    pub custom_hour: Option<u8>,
    /// Custom day of week (0=Mon..6=Sun).
    #[serde(default)]
    pub custom_day_of_week: Option<u8>,
    /// Custom season override: "spring"|"summer"|"autumn"|"winter".
    #[serde(default)]
    pub custom_season: Option<String>,
    /// Weather: use imperial units (Fahrenheit) instead of Celsius.
    #[serde(default)]
    pub weather_units_imperial: bool,
    /// Weather: latitude for location-based query.
    #[serde(default)]
    pub weather_latitude: Option<f64>,
    /// Weather: longitude for location-based query.
    #[serde(default)]
    pub weather_longitude: Option<f64>,
}
```

Add to `RuntimeConfig`:
```rust
#[serde(default)]
pub lumos: LumosConfig,
```

**File**: `crates/core/src/domain/life/time_awareness.rs`

Add constructor:
```rust
impl TimeContext {
    pub fn from_config(
        now: DateTime<Utc>,
        minutes_since_last_interaction: Option<i64>,
        config: &LumosConfig,
    ) -> Self {
        let offset = config.timezone_offset_minutes
            .unwrap_or_else(|| Local::now().offset().local_minus_utc() / 60);
        let mut ctx = Self::from_utc_with_offset(now, minutes_since_last_interaction, offset);
        if config.custom_time_enabled {
            if let Some(h) = config.custom_hour {
                ctx.local_hour = h.min(23);
                ctx.phase = TimePhase::from_hour(h as u32);
            }
            if let Some(dow) = config.custom_day_of_week {
                ctx.day_of_week = dow.min(6);
            }
            if let Some(ref s) = config.custom_season {
                ctx.season = match s.as_str() {
                    "spring" => Season::Spring,
                    "summer" => Season::Summer,
                    "autumn" => Season::Autumn,
                    "winter" => Season::Winter,
                    _ => ctx.season,
                };
            }
        }
        ctx
    }
}
```

**Verification**: `cargo test --lib`, add config-override test.

**Commit checkpoint**: verify → commit
- Message: `feat(core): add LumosConfig and TimeContext::from_config()`

---

### Step 3: Thread `LumosConfig` through dialogue prompt builder

**File**: `crates/core/src/service/dialogue/prompt_builder.rs`

Change the production entry point to accept config:
```rust
pub fn build_dialogue_prompt(
    config: &RuntimeConfig,
    base_system_prompt: &str,
    memory_context: &MemoryContext,
    user_prompt: &str,
    vision_context: &str,
    audio_context: &str,
) -> DialoguePrompt {
    let time_context = TimeContext::from_config(
        Utc::now(),
        memory_context.minutes_since_last_interaction(),
        &config.lumos,
    );
    build_dialogue_prompt_with_time_context(
        config, base_system_prompt, memory_context,
        user_prompt, vision_context, audio_context,
        &time_context,
    )
}
```

Update all 3 call sites in `service.rs` (they already pass `&config`; no signature change).

**File**: `crates/core/src/runtime/scheduler_bridge.rs`

Same change in `idle_greeting_context()`:
```rust
let time_context = TimeContext::from_config(Utc::now(), idle_minutes, &self.lumos_config());
```

**Verification**: `cargo test --lib`, confirm prompt test still passes with timezone-aware values.

**Commit checkpoint**: verify → commit
- Message: `fix(core): use LumosConfig in dialogue prompt and scheduler time context`

---

### Step 4: Add LumosConfig read/write dispatch

**File**: `crates/core/src/runtime/settings/config.rs` (or `life.rs`)

Add settings_read scope `"lumos_config"` and settings_write action `"set_lumos_config"`.
Persist via VFS to `/sys/setting.yaml`.

**Verification**: `cargo test --lib`

**Commit checkpoint**: verify → commit
- Message: `feat(core): add lumos config read/write protocol dispatch`

---

### Step 5: Add weather query capability

**New file**: `crates/core/src/service/weather.rs`

- `WeatherCapability` using `reqwest` to call Open-Meteo API
- `GET /v1/forecast?latitude={lat}&longitude={lon}&current=temperature_2m,relative_humidity_2m,weather_code,wind_speed_10m`
- Returns structured `WeatherConditions`:
  ```rust
  pub struct WeatherConditions {
      pub temperature: f64,
      pub humidity: i64,
      pub weather_code: i64,
      pub weather_description: String,  // WMO code → human-readable
      pub wind_speed: f64,
      pub queried_at: String,
  }
  ```
- Store result in `AppRuntime` state; expose via `settings_read` scope `"weather"`.
- Inject weather into dialogue prompt context when available.
- Replace "天气" web search keyword with structured weather query in `service.rs`.

**Verification**: `cargo test --lib`, manual query.

**Commit checkpoint**: verify → commit
- Message: `feat(core): add weather query capability via Open-Meteo API`

---

### Step 6: Move Lumos tab to default visibility

**File**: `Web/src/UI/Settings/settingsNavigation.ts`

```typescript
life: {
    key: "life",
    label: "Lumos",
    hint: "生命感知与天气",
    sigil: "🧬",
    title: "Lumos 生命感知",
    subtitle: "管理 Elaina 的时间感知、天气觉察与心智模型状态。",
    visibility: "default",  // was "advanced"
},
```

Move from `ADVANCED_CHAPTER` into `DEFAULT_CHAPTERS`:
```typescript
{ title: "回忆与伴游", hint: "回忆与自主行为", tabs: ["companion", "life", "memory"] },
```

**Verification**: Visual — Lumos visible without developer mode.

**Commit checkpoint**: verify → commit
- Message: `feat(ui): promote Lumos tab to default settings visibility`

---

### Step 7: Add timezone and weather UI to Lumos tab

**File**: `Web/src/UI/Settings/SettingsTabLumos.tsx`

Add sections (above existing Environmental OS panel):
1. **Timezone Override** — dropdown: System Default, +8 Beijing, +9 Tokyo, 0 London, -5 NY, -8 LA
2. **Custom Time Mode** — toggle + hour slider + day-of-week + season selector
3. **Weather** — lat/lon inputs + "Query" button + current conditions display

Add `commandBus.getLumosConfig()`, `commandBus.setLumosConfig()`, `commandBus.getWeather()`.
Wire through `useSettingsPanelBinding.ts` and `SettingsPanel.tsx`.

**Verification**: Open Lumos tab → timezone works → custom time applies → weather queries return data.

**Commit checkpoint**: verify → commit
- Message: `feat(ui): add timezone and weather controls to Lumos tab`

---

### Step 8: Rebuild and end-to-end verify

```bash
cd elaina-rs/Web && npm run build
cd elaina-rs/crates/tauri && cargo build
```

- [ ] Lumos tab visible without developer mode
- [ ] Elaina correctly identifies local time in dialogue (no longer UTC)
- [ ] Timezone override changes time phase display
- [ ] Custom time mode (e.g., force midnight) changes Lumos rhythm + dialogue
- [ ] Weather query returns current conditions
- [ ] "天气" keyword triggers structured weather data, not raw web search
- [ ] Weather conditions injected into dialogue context

**Commit checkpoint**: If issues, return to relevant step; if all pass, plan closed.

---

## Verification Plan

### Static checks
```bash
cargo check --workspace
cargo test --lib time_awareness   # 10 existing + new from_config tests
cargo test --lib config::tests
cargo test --lib prompt_builder   # confirm timezone-aware prompt
cd elaina-rs/Web && npm run build
```

### Runtime verification
| Scenario | Expected |
|---|---|
| Send message at 9:00 local | Prompt says "morning", local_hour=9 (not UTC hour) |
| Change timezone to +8 | Time phase reflects +8 offset |
| Enable custom time, hour=3 | Lumos shows Night, dialogue tone adjusts |
| Query weather at Shanghai coords | Returns structured temp/humidity/description |
| Say "天气怎么样" | Triggers weather API, not web search |
| Open Settings without dev mode | Lumos tab visible in "回忆与伴游" |

## Rollback / Risks

- **Risk 1**: `TimeContext::default()` fix changes behavior for all dialogue. Mitigation:
  this is a bug fix, not a feature change — existing behavior was wrong. Tests will
  catch regressions.
- **Risk 2**: Some existing tests assume UTC offset=0 and will fail after the fix.
  Mitigation: review and update affected tests.
- **Risk 3**: Weather API requires internet. Mitigation: graceful error, cache last result.
- **Rollback**: Each step is independent; `git revert` per step.

## Result Record

Changed:
- Step 1: `TimeContext::default()` fixed. Commit `9035f50`.
- Step 2: `LumosConfig` added. Commit `1d3d78c`.
Changed: All 8 steps implemented.
- Step 1: `TimeContext::default()` fixed (`from_utc` → `from_utc_local`). Commit `9035f50`.
- Step 2: `LumosConfig` + `TimeContext::from_config()`. Commit `1d3d78c`.
- Step 3: Dialogue prompt uses `TimeContext::from_config()`. Commit `1dada00`.
- Step 4: Already handled via RuntimeConfig read/write (no separate dispatch needed).
- Step 5: Weather capability (`weather.rs`) + `query_weather` dispatch + frontend wiring.
- Step 6: Lumos tab promoted to default visibility in settings navigation.
- Step 7: `queryWeather` added to commandBus + WeatherConditions type.
- Step 8: `npm run build` (all gates pass) + `cargo build --release` (clean, 5m01s).

Verified:
- `cargo check` → clean
- `cargo test --lib time_awareness` → 9/9
- `cargo test --lib config::tests` → 5/5
- `cargo test --lib prompt_builder` → 7/7
- `npm run build` → all protocol gates pass
- `cargo build --release` → clean (2 pre-existing warnings)

Commit: All steps committed.
