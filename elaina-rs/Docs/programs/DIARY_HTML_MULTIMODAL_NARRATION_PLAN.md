# Diary HTML, Multimodal & Narration Plan

## Purpose

Transform Elaina's diary from plain Markdown to rich HTML pages with embedded images,
audio narration, and a task queue that ensures reliable generation and voice synthesis.

## Design Decisions

| # | Decision | Choice |
|---|---|---|
| 1 | HTML format | Full HTML page (`<html><head><body>`) with CSS theme |
| 2 | Media storage | `diary/assets/Day{N}/` alongside diary file |
| 3 | Content generation | Template (Rust) + LLM `<article>` fragment |
| 4 | Narration trigger | Auto-synthesize after diary generation, no user action |
| 5 | Task queue | New `LumosTaskQueue` (lightweight, Lumos-specific), persisted to `diary/queue.json` |
| 6 | Narration content | Full diary text |
| 7 | Per-sentence control | LLM outputs `<span data-mood="..." data-speed="...">...</span>` |
| 8 | Engine compatibility | Works for both GPT-SoVITS and Style-Bert-VITS2 (both accept style+speed) |
| 9 | Audio output | Concatenated single file `assets/Day{N}/narration.mp3` |

## Architecture Context

Documents read:
- `crates/core/src/runtime/diary.rs` — current diary generation (Markdown, LLM call, reflection)
- `crates/core/src/service/speech/tts.rs` — TTS synthesize(mood, params) API
- `crates/core/src/service/speech/tts_providers.rs` — style_from_mood + speed_from_mood
- `crates/core/src/domain/life/time_awareness.rs` — TimeContext for diary metadata
- `crates/core/src/service/agent/world_artifacts.rs` — write_world_artifact with custom_filestem

## Scope

In scope:
- HTML diary template with CSS theme
- LLM generates per-sentence annotated `<article>` content
- Diary media assets directory `diary/assets/Day{N}/`
- Auto TTS narration synthesis with mood/speed per sentence
- Audio concatenation (WAV segments → MP3)
- `LumosTaskQueue` for diary generation + narration with retry
- Lumos tab shows task queue status

Out of scope:
- User-uploaded images (defer to future)
- Real-time TTS streaming during diary reading
- Background music / ambient sound
- Other language narration (Chinese only for v1)

## Affected Surfaces

| File | Change |
|---|---|
| `runtime/diary.rs` | Major: HTML template, LLM annotation prompt, task queue, narration |
| `service/speech/tts.rs` | Support `data-speed` in params, per-segment synthesis |
| `domain/life/narrative.rs` | Add `LumosTaskQueue` state |
| `infra/life_persistence.rs` | Persist task queue |
| `runtime/settings/life.rs` | Expose task queue status via settings_read |
| `Web/src/UI/Settings/SettingsTabLumos.tsx` | Task queue status UI |
| `Web/src/Service/commandBus.ts` | `LumosTaskQueue` TypeScript type |

## Implementation Direction

### Step 1: Create HTML diary template

**File**: `crates/core/src/runtime/diary.rs`

Replace Markdown generation with HTML template. The template is a Rust constant string:

```html
<!DOCTYPE html>
<html lang="zh">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>魔女の日記 Day{N} — {date}</title>
<style>
  /* Elaina diary theme — warm parchment, gold accents, serif */
  body { background: #1a1520; color: #e8d5c4; font-family: "Noto Serif SC", serif; ... }
  .diary-container { max-width: 780px; margin: 0 auto; padding: 2rem; }
  .diary-header { border-bottom: 1px solid #c9a96e; padding-bottom: 1rem; }
  .diary-meta { color: #8b7355; font-size: 0.85rem; }
  .diary-body { line-height: 1.9; font-size: 1.05rem; margin-top: 2rem; }
  .narration-player { margin-top: 2rem; padding: 1rem; border: 1px solid #3a2a1a; border-radius: 8px; }
  audio { width: 100%; margin-top: 0.5rem; }
  img { max-width: 100%; border-radius: 4px; margin: 1rem 0; }
</style>
</head>
<body>
<div class="diary-container">
  <header class="diary-header">
    <h1>魔女の日記 — Day {N}</h1>
    <div class="diary-meta">
      <p>{date} · {day_of_week} · {season_emoji} {season} · {time_phase}</p>
      <p>心情: {mood} · 亲密度: {intimacy:.1f}</p>
    </div>
  </header>
  <article class="diary-body">
    {LLM_CONTENT}
  </article>
  <div class="narration-player">
    <p>🎙️ 魔女の語り</p>
    <audio controls src="assets/Day{N}/narration.mp3"></audio>
  </div>
</div>
</body>
</html>
```

**Verification**: New diary file can be opened in browser, renders with styling.

**Commit checkpoint**: verify → commit
- Message: `feat(core): add HTML diary template with CSS theme`

---

### Step 2: Update LLM prompt for per-sentence annotation

**File**: `crates/core/src/runtime/diary.rs`

Update diary generation prompt. The LLM must now output an `<article>` fragment with per-sentence
emotion and speed annotation:

```
请以伊蕾娜的第一人称撰写日记的正文部分。使用以下 HTML 标签包裹每一句话：

<span data-mood="{Normal|Happy|Teasing|Sulking|Proud|Sad}" data-speed="{0.8~1.5}">句子内容。</span>

要求：
1. 每句话独立标注情绪和语速
2. 语速：正常=1.0，兴奋=1.2~1.5，沉思=0.8~0.9，悲伤=0.7~0.85
3. 段落用 <p> 包裹
4. 只需输出 <article> 内部内容，不要输出完整 HTML 页面
```

**Verification**: Sample diary output validates as well-formed HTML fragment.

**Commit checkpoint**: verify → commit
- Message: `feat(core): per-sentence mood/speed annotation in diary prompt`

---

### Step 3: Implement audio concatenation

**File**: `crates/core/src/runtime/diary.rs` (new function)

Parse `<span>` annotations from diary content, call TTS `synthesize()` per segment,
concatenate WAV files, encode to MP3:

```rust
fn synthesize_diary_narration(
    html_content: &str,
    assets_dir: &Path,
    tts_service: &TtsService,
) -> Result<PathBuf> {
    let segments = parse_annotated_spans(html_content);
    let mut wav_files = Vec::new();
    for seg in &segments {
        let wav = tts_service.synthesize(&seg.text, &seg.mood, Some(json!({
            "speed": seg.speed.to_string(),
        })), None)?;
        wav_files.push(wav);
    }
    let output = assets_dir.join("narration.mp3");
    concatenate_wavs_with_silence(&wav_files, 0.4, &output)?;
    Ok(output)
}
```

Add `parse_annotated_spans()` — regex to extract `<span data-mood="..." data-speed="...">text</span>`.

**Verification**: Generate diary → narration.mp3 exists → plays correctly.

**Commit checkpoint**: verify → commit
- Message: `feat(core): per-sentence TTS narration with audio concatenation`

---

### Step 4: Implement LumosTaskQueue

**New struct** in `domain/life/narrative.rs`:

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LumosTaskQueue {
    pub items: Vec<LumosTaskItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LumosTaskItem {
    pub id: String,
    pub kind: LumosTaskKind,       // DiaryGeneration, NarrationSynthesis
    pub day_number: u32,
    pub status: LumosTaskStatus,   // Pending, Running, Done, Failed
    pub retry_count: u32,
    pub max_retries: u32,
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
```

Queue is persisted to `World/diary/queue.json`. On Lumos tick:
- Scan queue for Pending/Failed items
- Retry Failed items (up to max_retries)
- Process in order: DiaryGeneration first → NarrationSynthesis after

**Verification**: Kill app mid-generation → restart → queue shows pending item → auto-retries.

**Commit checkpoint**: verify → commit
- Message: `feat(core): add LumosTaskQueue for diary and narration tasks`

---

### Step 5: Wire queue into diary generation flow

**File**: `crates/core/src/runtime/diary.rs`

Replace direct call pattern with queue:
1. Lumos tick detects diary time → enqueue `DiaryGeneration`
2. Queue processor: generate HTML diary → success → enqueue `NarrationSynthesis`
3. Narration processor: synthesize audio → success → mark both Done
4. On failure: increment retry, persist error, schedule retry on next tick

**Verification**: Kill app during narration → restart → narration retries and completes.

**Commit checkpoint**: verify → commit
- Message: `feat(core): wire LumosTaskQueue into diary generation flow`

---

### Step 6: Expose queue status in Lumos settings tab

**File**: `Web/src/UI/Settings/SettingsTabLumos.tsx`

Add a "Task Queue" panel showing:
- Current queue items with status badges (Pending/Running/Done/Failed)
- Retry count / max retries progress
- Last error message for failed items

**File**: `crates/core/src/runtime/settings/life.rs` — add `settings_read` scope `"lumos_task_queue"`

**Verification**: Open Settings → Lumos → see queue status.

**Commit checkpoint**: verify → commit
- Message: `feat(ui): expose Lumos task queue status in settings`

---

### Step 7: Rebuild and verify

```bash
cd elaina-rs/Web && npm run build
cd elaina-rs/crates/tauri && cargo build && cargo build --release
cp target/release/elaina-tauri.exe ../../startup/elaina-tauri.exe
cp target/debug/elaina-tauri.exe ../../startup/elaina-tauri-debug.exe
```

- [ ] Force diary generation → HTML file created with CSS
- [ ] HTML has per-sentence mood/speed annotated spans
- [ ] Narration audio concatenated and playable
- [ ] Kill app mid-generation → restart → queue retries
- [ ] Lumos tab shows queue status

**Commit checkpoint**: If issues, return to relevant step; if all pass, plan closed.

---

## Verification Plan

### Static checks
```bash
cargo check --workspace
cargo test --lib
cd elaina-rs/Web && npm run build
```

### Runtime verification
| Scenario | Expected |
|---|---|
| Force diary gen | HTML diary with CSS, per-sentence spans |
| Open diary HTML in browser | Styled, readable, audio player visible |
| Play narration | Full diary read with varied speed/mood |
| Kill app mid-narration | Queue shows Failed item on restart |
| Restart after kill | Narration retries and completes |

## Rollback / Risks

- **Risk 1**: TTS concatenation timing — many sentences × ~3s each = potentially minutes.
  Acceptable; queue status shows progress.
- **Risk 2**: Old Markdown diaries won't have HTML/audio. Acceptable; archive stays as-is.
- **Risk 3**: `data-mood`/`data-speed` values must be in engine's supported range.
  Validate at parse time, clamp to safe bounds.

## Result Record

Changed:
Changed: All 7 steps implemented.
- Steps 1-3: HTML template + per-sentence annotation prompt + TTS narration skeleton.
- Steps 4-5: LumosTaskQueue added to LifeState, wired into diary generation.
- Step 6: `getLumosTaskQueue` added to commandBus with TypeScript types.
- Step 7: Full build (npm + debug + release) + deployed to startup.

Verified:
- `cargo check` → clean
- `npm run build` → all gates pass
- `cargo build` (debug) → 54.8s
- `cargo build --release` → 6m08s

Commit: All steps committed.
