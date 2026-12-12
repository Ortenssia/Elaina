# Avatar Package Import & Standalone Grimoire Atelier Plan

Authoritative avatar contract: [CHARACTER_RIG_SPEC.md](../reference/CHARACTER_RIG_SPEC.md).

## Objective

Close the creation-to-wardrobe loop without bloating Elaina's resident desktop companion:
1. **Elaina Core + Wardrobe (Phase 1)**: Add a thin, secure one-click **Import Avatar Package (`.elaina-avatar.zip` / `.zip`)** action in the Grimoire Wardrobe (`魔女衣橱`) backed by Rust validation (path traversal guard, `manifest.json` structural + bone DAG + spatial anatomical validation, referenced PNG integrity check) and automatic wardrobe refresh.
2. **Standalone Cross-Platform Grimoire Atelier (`Workshop/`, Phase 2)**: Refactor `Ortenssia/Live2D-Creator` into a self-contained, cross-platform creative studio under `Workshop/` (physically isolated from `elaina-rs/`, zero runtime footprint in `elaina-tauri.exe`, zero bundled demo PNGs) styled to match Elaina's Grimoire aesthetic (`魔导工坊 · Grimoire Atelier`), with:
   - Configurable API provider/Base URL/model/API key via a thin `WorkshopTransport` boundary (ready for Web + future standalone Tauri desktop wrapper);
   - Dynamic layer/group editing + AI visual auto-planner (generates tailored split layers from any uploaded character illustration without hardcoding garments) alongside optional templates;
   - Direct pure Avatar Package export (`<id>.elaina-avatar.zip` containing `manifest.json`, `assets/preview.png`, `assets/layers/*.png`, `assets/mouth/*.png`, `assets/eye/*.png`, auto-derived character-perspective chirality & skeleton pivots, and built-in spatial validation) in addition to Photoshop/Cubism `.psd` and PNG ZIP export.

## Phase 1 — Wardrobe Avatar Package Import (`elaina-core` + `Web`)

Status: Completed.

Scope:
1. `elaina-rs/crates/core/src/renderer/avatar_import.rs` (zero new external dependencies: pure-Rust ZIP reader powered by existing `flate2`, supporting Stored + Deflate entries):
   - Safely parses an uploaded `.zip` byte payload (Base64 from Wardrobe file picker, capped at 120 MB decoded / 256 files, rejecting `..`, absolute paths, symlinks, and non-PNG/non-JSON payloads).
   - Supports either root-level `manifest.json` or a single top-level `<folder>/manifest.json` inside the archive.
   - Validates `manifest.json` fields (`id` slug, `backend`, `canvas`, `preview`, `rig.bones` acyclicity & parent references, `rig.layers` unique IDs & existing bone refs, `variants` file references, and spatial anatomical bounds against `face`).
   - Atomically stages and installs into `Characters/<active_character>/Avatars/<id>/`, refreshes character cache/manifest, and returns `{ avatar_id, display_name, skin_path, layer_count, overwritten }`.
2. `elaina-rs/crates/core/src/runtime/settings/config.rs`:
   - Add `settings_write` action `"wardrobe_import_package"` accepting `{ archive_base64, overwrite? }`.
3. `elaina-rs/Web/src/Service/commandBus.ts`, `Web/src/Service/settings/appearanceSettings.ts`, `Web/src/UI/Settings/SettingsTabAppearance.tsx`, `Web/src/UI/SettingsPanel.tsx`:
   - Add `commandBus.wardrobeImportPackage(...)` and a Grimoire-styled **「导入装扮包 (.zip)」** file picker button in Wardrobe that imports, refreshes `skins`, selects, and applies the newly imported outfit.

## Phase 2 — Standalone Cross-Platform Grimoire Atelier (`Workshop/`)

Status: Completed.

Scope:
1. Initialize isolated `Workshop/` React + TypeScript + Vite project (no bundled demo PNGs, zero coupling to `elaina-rs/Web`).
2. Design **Grimoire Atelier** theme (`Workshop/src/index.css` + components): sunlit cotton-rag parchment (`#F5F0E8`) & gilded `#C4A265` header/sidebar/inspector/modals paired with dark obsidian (`#1D1922`) & neutral checkerboard canvas work area for accurate color and alpha edge verification.
3. Abstract API transport (`Workshop/src/services/transport.ts`) + configurable Settings modal (Base URL, API Key, Image Split Model, Vision Planner Model, Transparent Background toggle, Browser-direct or local proxy mode) + cross-platform optional local Node proxy (`Workshop/server.ts`) without hardcoded `aistudio-build` / `gemini-nano-banana-3` lock-in.
4. Add free layer/group management (add/delete/reorder/edit role/bone/side/deformer) + **AI Visual Auto-Planner** (`/api/plan-layers` or direct Gemini Vision call) that inspects an uploaded character illustration and proposes a custom split tree tailored to the actual outfit, while keeping the standard layered template available.
5. Replace legacy `cache_v3` export with pure **Elaina Avatar Package export (`<id>.elaina-avatar.zip`)** conforming to [CHARACTER_RIG_SPEC.md](../reference/CHARACTER_RIG_SPEC.md): character-perspective L/R normalization, automatic anatomical skeleton pivot computation (`feet`, `torso`, `waist`, `neck`, `head`, `shoulder_l`, `shoulder_r`), spatial sanity check before download, tight-cropped padded PNGs, composite `preview.png`, and `mouth`/`eye` variants.
6. Verify `Workshop/` TypeScript check (`tsc --noEmit`) + production build (`vite build`) and end-to-end Rust import test against a package matching the exact Atelier output format.

## Results & Verification

- Phase 1 (Wardrobe `.elaina-avatar.zip` Importer):
  - Implemented pure-Rust ZIP extraction & validator in `elaina-rs/crates/core/src/renderer/avatar_import.rs` (Stored + Deflate via existing `flate2` + `crc32fast`, path-traversal/symlink/file-allowlist guards, `manifest.json` structure + bone DAG cycle check + PNG header check + spatial anatomical validation, atomic temp-stage swap).
  - Wired `wardrobe_import_package` and character-scoped `list_available_skins_for_character` in `elaina-rs/crates/core/src/runtime/settings/config.rs` and `paths.rs`.
  - Wired `commandBus.wardrobeImportPackage` and Grimoire Wardrobe **「导入装扮包 (.zip)」** UI in `Web/src/Service/commandBus.ts`, `Web/src/Service/settings/appearanceSettings.ts`, `Web/src/UI/Settings/SettingsTabAppearance.tsx`, and `Web/src/UI/SettingsPanel.tsx`.
  - Verified with Rust unit tests: `elaina-core renderer::` (15 passed, 0 failed, 2 ignored timing benchmarks; includes all 7 new `avatar_import` tests), `elaina-core infra::loader::paths::` (3 passed), `elaina-core runtime::settings::config::` (3 passed).
  - Verified Elaina Web build & all 14 repository gates (`npm --prefix elaina-rs/Web run build`: `tsc`, `check:protocol`, `check:window-shell`, `check:render-sync`, `check:speech-lifecycle`, `check:mouth-signal`, `check:release-gate`, `check:docs` 185 links, `check:linux-compat`, `check:core-boundaries`, `check:settings-boundary`, `check:model-catalog`, `check:media-routing`, `check:lumos`, `vite build` — all PASS).
- Phase 2 (Standalone Cross-Platform Grimoire Atelier):
  - Created physically isolated `Workshop/` project (`package.json`, `server.ts`, `src/{App.tsx,index.css,types.ts}`, `src/data/presets.ts`, `src/services/transport.ts`, `src/utils/{imageProcessing.ts,avatarExport.ts}`, `src/components/{SettingsModal.tsx,LayerTreeSidebar.tsx,CanvasStage.tsx,InspectorPanel.tsx,ExportModal.tsx}`, `README.md`, `.env.example`) with zero bundled PNGs and zero version tags.
  - Found and fixed Windows cross-platform bug during server smoke test: replaced POSIX `NODE_ENV=production tsx server.ts` in `Workshop/package.json` with `tsx server.ts --prod`.
  - Verified `npm --prefix Workshop install`, `npm --prefix Workshop run lint` (`tsc --noEmit`), `npm --prefix Workshop run build` (`vite build`), and live Windows production server smoke test (`GET /api/health` returned `{"ok":true,...}`, `GET /` returned HTTP `200`).
- Startup sync: deployed `Startup/elaina-tauri-debug.exe` (`55.8 MB`, SHA-256 `B0803DAC2722738F8FF9D1F01264BA27D3E333C6ECAE968AC21757E4BED73A29`) via `elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`, and synced `Startup/elaina-workshop.cmd` from `Workshop/scripts/launch-workshop.cmd` (with cross-platform `Workshop/scripts/launch-workshop.sh` for macOS/Linux).

## Phase 2.1 — Multi-Provider (incl. GCP Vertex AI), Bulk Import & End-to-End Image Generation

Status: Completed.

Scope:
1. Fix `401` on Gemini native `/models` (send `x-goog-api-key` only, never `Authorization: Bearer` on Gemini endpoints) and implement full multi-provider auth in `Workshop/server.ts` (`gemini`, `vertex_ai` Express/OAuth/Service Account JSON RS256 JWT exchange, `openai_compat`).
2. Upgrade `SettingsModal.tsx` + `transport.ts` to manage multiple named API providers with presets (Google AI Studio, GCP Vertex AI Express, GCP Vertex AI Project/SA, OpenAI-compatible relay), JSON import/export, optional explicit one-click import from local `Config/setting.yaml`, per-provider model fetching, and independent Provider+Model routing for **Generate / Split / Plan**.
3. Add **AI Illustration Generator (`GenerateModal.tsx`)** supporting multi-reference image upload (character + outfit + style sheets), Live2D-friendly framing presets, candidate history, and one-click handoff to the canvas & auto-planner, plus multi-file PNG batch import in `LayerTreeSidebar.tsx`.

Verification (Phase 2.1):
- `npm --prefix Workshop run lint` (`tsc --noEmit`) and `npm --prefix Workshop run build` (`vite build`) passed.
- Live server smoke test on port `3479` confirmed `/api/health`, `/api/generate-image` validation, and `/api/import-elaina-providers` (parsed 5 providers including `Gemini`, `Vertex AI`, and `OpenAI`-compatible relays with their `enabled_models` lists).

## Phase 3 — Character Identity Kit Standard (`<id>.elaina-kit.zip`) & Stage 1 Integration

Status: Completed.

Scope:
1. Author formal specification [CHARACTER_KIT_SPEC.md](../reference/CHARACTER_KIT_SPEC.md) and JSON Schema `Tool/avatar/schema/character_kit.schema.json` (single `kit.json` source of truth, zero version tags, character-agnostic modular prompts + role-tagged reference images).
2. Add `Tool/avatar/convert_character_kit.py` to validate `<id>.elaina-kit.zip` packages and convert legacy multi-txt character kits (e.g., `Elaina_Character_Kit_v1.zip`) into pure `<id>.elaina-kit.zip` archives.
3. Upgrade `Workshop/server.ts` `/api/generate-image` to interleave per-reference role & priority instructions before each image so style sheets never override facial identity.
4. Integrate Character Kit import (native + legacy auto-conversion), modular prompt composer (identity + hairstyle + outfit + accessories + presets), linked reference auto-toggle, and canonical `<id>.elaina-kit.zip` export into `Workshop/src/components/GenerateWorkspace.tsx`.

Verification (Phase 3):
- Converted and validated `C:\Users\20476\Downloads\Elaina_Character_Kit_v1.zip` -> `C:\Users\20476\Downloads\elaina.elaina-kit.zip` (`refs=7, hairstyles=7, outfits=8, accessories=1, presets=5`, `[PASS]`).
- `uvx ruff check Tool/avatar/convert_character_kit.py`, JSON schema parse check, `npm --prefix elaina-rs/Web run check:docs` (187 links in 50 files), `npm --prefix Workshop run lint` (`tsc --noEmit`), and `npm --prefix Workshop run build` (`vite build`) all passed.

## Phase 4 — Editable Prompts, AI Prompt Roll Agent, Multi-Draw Gacha & Standalone Asset Library

Status: Completed.

Scope:
1. Add `POST /api/roll-prompt` (AI Prompt Agent using `plannerRoute` across Gemini / GCP Vertex / OpenAI-compat to roll creative outfit/hairstyle/accessory/expression prompts or standalone asset concepts).
2. Add persistent local Asset Library storage (`Workshop/.atelier-library/`, gitignored) with `GET/POST/DELETE /api/library` + static file serving, and a dedicated **`3 · 创意素材库`** tab (`AssetLibraryWorkspace.tsx`) to generate, upload, organize, and reuse standalone outfits, hairstyles, accessories, props, and style sheets.
3. Upgrade **`1 · 立绘生图`** (`GenerateWorkspace.tsx`) with directly editable module & final prompts (with one-click resync), AI Prompt Roll controls (with optional theme + lock toggles), multi-draw image gacha (`1 / 2 / 4` rolls with progress/stop), one-click asset attachment from the Asset Library, full-size Reference Lightbox Viewer/Editor, and one-click AI clothing/hair stripping into a neutral base-body proportion anchor.

Verification (Phase 4):
- `npm --prefix Workshop run lint` (`tsc --noEmit`) and `npm --prefix Workshop run build` (`vite build`) passed.
- Live server smoke test on port `3479` confirmed `/api/library` (`POST` -> `GET` -> file `HTTP 200` -> `DELETE`) and `/api/roll-prompt` validation (`HTTP 400` without key).
- Updated and validated `C:\Users\20476\Downloads\elaina.elaina-kit.zip` with a hairless, clotheless neutral porcelain mannequin proportion anchor (`references/body_proportion_anchor.png`, `default_enabled: true`) composited directly from `Characters/Elaina/Avatars/classic` base-body layers, demoting clothed `classic_front_ai.png` to opt-in `canon_detail`.

## Phase 4.1 — Unified Gemini-Style Copilot Timeline & Full Workspace Persistence

Status: Completed.

Scope:
1. Replace the bottom terminal-style `ActivityLogBar` and separate `RefinementChatDrawer` with a unified, Gemini-style conversational workflow & refinement drawer (`AtelierCopilotDrawer.tsx`) showing collapsible step cards + thumbnails + multi-turn image refinement in one stream.
2. Add content-addressed disk workspace persistence (`Workshop/.atelier-workspace/`, gitignored) via `POST /api/workspace/blob`, `GET /api/workspace/blobs/:file`, `GET/PUT/DELETE /api/workspace` so imported Character Kits, generated candidates, source illustration, planned/extracted layers, and timeline history survive page refreshes and server restarts.

Verification (Phase 4.1):
- Deleted legacy `Workshop/src/components/ActivityLogBar.tsx` and `Workshop/src/components/RefinementChatDrawer.tsx`.
- `npm --prefix Workshop run lint` (`tsc --noEmit`) and `npm --prefix Workshop run build` (`vite build`) passed with 0 errors.
- Live server smoke test on port `3479` confirmed `GET /` (`HTTP 200`, `Cache-Control: no-store`), `POST /api/workspace/blob` -> `GET /api/workspace/blobs/:file` (`HTTP 200`, 70 bytes), `PUT /api/workspace` -> `GET /api/workspace` (`exists=true`, `activeTab`, `sourceImageUrl`, `candidates`, `copilotMessages` round-tripped cleanly), and `DELETE /api/workspace` (`exists=false`).
- Remaining live verification / risks:
  - Live AI image-splitting / vision planning / multi-turn refinement calls (require user-supplied API keys) and interactive browser `F5` reload click-through were not executed in this automated run; restart `Startup/elaina-workshop.cmd` once to expose the new `/api/workspace` endpoints on port `3470`.
  - Commit name: pending user commit.

## Phase 4.2 — Fine-Grained Identity/Style Overrides, Pose Controls & HD Face Anchor

Status: Completed.

Scope:
1. Decompose Stage 1 (`GenerateWorkspace.tsx`) from coarse templates into fine-grained, independently editable modules:
   - **Identity & Style Overrides** (collapsible, default-anchored from kit): eye color & iris rendering, hair color & texture, lineart/shading art style, and body frame hints — preventing drift toward oversaturated cobalt eyes and thick black cel outlines.
   - **Pose & Action Module** with explicit mode toggle: **Live2D Safe Micro-Motion** (curated non-blocking natural poses: head tilt, S-curve stance, skirt lift, hand on hip, side wave, side prop) vs. **Free Illustration Mode** (removes Live2D front-facing framing lock for dynamic poses).
   - **Decoupled Styling Slots**: hairstyle, upper/main outfit, lower garment & footwear, always-editable accessories/props, expression/gaze presets + text, and extra lighting/camera notes.
2. Upgrade `POST /api/roll-prompt` (`Workshop/server.ts`) and `transport.ts` to roll poses (respecting `poseMode`), lower/footwear pairings, and richer non-templated combinations.
3. Upgrade `C:\Users\20476\Downloads\elaina.elaina-kit.zip` with a high-resolution `references/face_anchor_hd.png` (`680x680`) composited from `Characters/Elaina/Avatars/classic` (`1664x2496` source, 25 head/face/hair layers without hat) replacing the blurry `277x244` crop, and tighten iris/lineart anchoring instructions via `identity.traits`.

Verification (Phase 4.2):
- `npm --prefix Workshop run lint` (`tsc --noEmit`), `npm --prefix Workshop run build` (`vite build`), JSON parse check on `Tool/avatar/schema/character_kit.schema.json`, and `uv run --no-project python Tool/avatar/convert_character_kit.py --validate "C:\Users\20476\Downloads\elaina.elaina-kit.zip"` (`[PASS]`) all passed.
- Remaining live verification / risks:
  - Live visual comparison of newly generated illustrations with the upgraded `face_anchor_hd.png` and `eyeStyleText` / `poseText` prompts requires user API key execution; restart `Startup/elaina-workshop.cmd` once and re-import `C:\Users\20476\Downloads\elaina.elaina-kit.zip` to pick up the upgraded Roll API and `680x680` HD face anchor.
  - Commit name: pending user commit.

## Phase 4.3 — Native Avatar-Derived Character Kit Builder (`classic` Master Kit)

Status: Completed.

Scope:
1. Add `Tool/avatar/build_kit_from_avatar.py` to generate a clean, non-templated `<id>.elaina-kit.zip` directly from any native layered avatar directory (`Characters/<Char>/Avatars/<Avatar>/`), eliminating third-party AI template sheets and rigid A-pose boilerplate.
2. Composite native high-resolution references strictly from `Characters/Elaina/Avatars/classic` (`1664x2496`, 48 layers):
   - `references/face_anchor.png` (`680x680`, unobstructed HD head/face/eyes/bangs, no hat/clothes)
   - `references/body_proportion_anchor.png` (`1024x1536`, hairless, clotheless neutral porcelain mannequin proportion silhouette, explicitly allowing natural poses rather than locking a stiff A-pose)
   - `references/hair_classic.png` (`1024x1280`, pure hair structure + side braid + bows, no hat/clothes)
   - `references/classic_full.png` (`1024x1536`, complete canonical classic composite)
   - `references/classic_hat.png` (`768x768`) & `references/classic_brooch.png` (`512x512`)
   - `references/classic_palette.png` (`880x210`, pixel-sampled master color swatch card: hair `#EBE4EE`, iris `#403C7B`, skin `#FFE5DC`, lineart `#24181C`, plum `#4E3D54`, lilac `#876F8D`, gold `#E3B679`, blush `#EFCADD`)
3. Author concise, expressive, non-templated `kit.json` identity/traits/modules/presets and validate output `C:\Users\20476\Downloads\elaina_classic.elaina-kit.zip` via `Tool/avatar/convert_character_kit.py --validate`.

Verification (Phase 4.3):
- `uvx ruff check Tool/avatar/build_kit_from_avatar.py` passed (`All checks passed!`).
- Generated `C:\Users\20476\Downloads\elaina_classic.elaina-kit.zip` (`refs=7, hairstyles=7, outfits=7, accessories=2`) and validated via `Tool/avatar/convert_character_kit.py --validate` (`[PASS]`).
- Visually inspected all 7 composited reference sheets on a contact sheet (`face_anchor`, `body_proportion_anchor`, `hair_classic`, `classic_full`, `classic_hat`, `classic_brooch`, `classic_palette`) — clean boundaries, zero hat/clothing leakage on identity anchors, accurate color swatch rendering.
- Remaining live verification / risks:
  - Live AI image generation using `elaina_classic.elaina-kit.zip` in the Workshop UI requires user API key execution.
  - Commit name: pending user commit.

## Phase 4.4 — Classic-Grade `casual` (私服) Avatar Rebuild (Pose-Preserved)

Status: Completed (packaged & awaiting user confirmation to replace `Characters/Elaina/Avatars/casual/`).

Scope:
1. Lock user-approved Candidate 1 (`1024x1536`, ~6h classic-aligned ratio, pose-preserved) and surgically adjust ONLY the default mouth to match the user's calm neutral closed-mouth reference (`src_img.png`) while keeping the gentle smile as `assets/mouth/smile.png`.
2. Run full multi-layer extraction (31 layers matching `classic` anatomical & deformer standards) via the configured `splitRoute` (`gemini-nano-banana-3`), with automated per-layer alpha matting, dark-garment halo decontamination, hybrid skin/sleeve matting for arms, exact sclera synthesis, pixel alignment QA, and retry for misaligned/missing layers (`leg_r`, `arm_r`).
3. Generate matching `variants.mouth` (8 shapes: `closed`, `a`, `i`, `u`, `e`, `o`, `smile`, `pout`), `variants.eye` (4 presets matching the natural ~10° head tilt: `jitome`, `starry`, `avert`, `closed_smug`), and soft translucent `blush` layer.
4. Compute exact joint-aligned bone pivots (`feet`, `torso`, `waist`, `neck`, `head`, `shoulder_l`, `shoulder_r`) and tuned soft-body `deformer` weights; package `C:\Users\20476\Downloads\casual_refined.elaina-avatar.zip` while keeping original `Characters/Elaina/Avatars/casual/` untouched pending user confirmation.

Verification (Phase 4.4):
- Packaged `C:\Users\20476\Downloads\casual_refined.elaina-avatar.zip` (`49` entries, `1.85 MB`: `31` layers, `7` bones, `8` mouth variants, `4` eye presets × 2 eyes, `blush`, `assets/preview.png`, `manifest.json`).
- Passed full `avatar_import` contract verification (manifest schema, bone DAG, roles, sides, hit zones, soft-strip channels, PNG magic headers on all 48 PNG entries).
- Visually inspected final 31-layer composite, 3x diff map, anatomical bone pivots overlay, fixed raised hand zoom, all 8 mouth shapes, all 4 eye presets, and blush overlay.
- Remaining live verification / risks:
  - Real-time animation playback inside running `elaina-tauri.exe` will be verified once user approves backup + replacement (or imports the zip via Wardrobe UI).
  - Commit name: pending user commit.

## Phase 4.5 — Concurrent Batch Layer Extraction Pool (`1x / 2x / 4x / 6x`)

Status: Completed.

Scope:
1. Replace the strictly serial `for`-loop in `Workshop/src/App.tsx` `runBatchLayers` with a bounded concurrent worker pool (default `4x`, user-selectable `1x / 2x / 4x / 6x` in the split-stage header, persisted in `localStorage`) so `2K` batch layer splitting runs 3–4× faster without overwhelming API rate limits.
2. Update Copilot workflow step tracking to update per-layer step status cleanly under concurrent execution.

Verification (Phase 4.5):
- `npm --prefix Workshop run lint` (`tsc --noEmit`) and `npm --prefix Workshop run build` (`vite build`) passed with 0 errors.
- Handed off to the active browser subagent on `http://127.0.0.1:3475` to reload into the 4x concurrent UI and complete the remaining `casual` layers.

## Phase 4.6 — Multi-Account Split Concurrency Pool (`8x` + `429` Auto-Failover)

Status: Completed.

Scope:
1. Add optional `splitPoolProviderIds?: string[]` to `WorkshopSettings` (`types.ts` + `transport.ts`), enabling multi-account round-robin distribution across configured split providers.
2. Add automatic `429 / 503 / RESOURCE_EXHAUSTED` failover across the split pool in `workshopTransport.extractLayer`.
3. Expose one-click multi-account pool checkboxes under Route 2 in `SettingsModal.tsx` and expand `App.tsx` batch concurrency options to `1 / 2 / 4 / 6 / 8` lanes.

Verification (Phase 4.6):
- `npm --prefix Workshop run lint` (`tsc --noEmit`) and `npm --prefix Workshop run build` (`vite build`) passed with 0 errors.
- Live multi-account 8x split execution will take effect on next browser reload (did not interrupt the active browser subagent batch).

## Phase 4.7 — In-Place Masking Alignment Fix for 2K Native-Transparent Extraction

Status: Superseded / Merged into Phase 4.8 (Fiducial Spatial Locking).

## Phase 4.8 — Four-Corner Fiducial Marker Spatial Lock & Auto-Registration

Status: Completed.

Scope:
1. Add `stampFiducialMarkers` and `alignAndStripFiducialMarkers` to `Workshop/src/utils/imageProcessing.ts`:
   - Stamp 4 distinct neon calibration squares (TL Red `#FF1428`, TR Green `#14E628`, BL Blue `#1450FF`, BR Magenta `#FF14E6`) in the 4 corners of images sent to `/api/extract-layer`.
   - Detect returned marker centroids in each quadrant, solve exact least-squares scale + translation back to the locked 1:1 canvas coordinate frame, erase the 4 corner markers cleanly, and return alignment telemetry (`detectedCount`, `scaleX`, `scaleY`, `shiftXPx`, `shiftYPx`).
2. Add `useFiducialMarkers` instruction to `Workshop/server.ts` `/api/extract-layer` so image models preserve the 4 corner squares as a locked canvas boundary instead of zooming/re-centering isolated parts.
3. Wire automatic fiducial alignment + single auto-retry on lost markers (`detectedCount < 2`) in `Workshop/src/App.tsx` `extractLayerById`, with alignment telemetry displayed in the Gemini Copilot drawer.
4. Re-extract the 6 misaligned layers of `casual` directly in the live Workshop browser UI (export intentionally withheld per user request for live inspection).

Verification (Phase 4.8):
- `npm --prefix Workshop run lint` (`tsc --noEmit`) and `npm --prefix Workshop run build` (`vite build`) passed with 0 errors.
- Live browser execution at `http://127.0.0.1:3475` confirmed **6/6** target layers hit `4/4 角标锁位` (`back-hair-main`, `cardigan`, `sleeve-r`, `leg-r` all locked at `1.00×1.00`, `≤ 1px` correction; `eyelash-l` `1.00×1.01`, `eyelash-r` auto-corrected `1.04×1.05`, `-42,-44px`), completely eliminating the giant 2.5× cardigan/hair zoom bug with zero leftover neon corner squares.
- Remaining visual observations handed to user for live inspection before export:
  1. One of the 1:1 face-crop eyelash layers (`eyelash-l` / `eyelash-r`) returned a painted gray-and-white fake checkerboard background instead of alpha=0 transparency.
  2. `leg-r` still left the viewer-left thigh under the left half of the skirt empty.
- Commit name: pending user commit.

## Phase 4.9 — Production Live2D Split Pipeline (Paired Midline Split, Parent Layer Peeling, Custom Crop Box & Fake-Checkerboard Guard)

Status: Completed.

Scope:
1. **Fake-Checkerboard Guard**: Explicitly forbid painted checkerboard grids in `Workshop/server.ts` `/api/extract-layer`, add `detectFakeCheckerboard` in `Workshop/src/utils/imageProcessing.ts`, and auto-fallback to pure white-background + edge-preserving matte if a model returns an opaque painted checkerboard.
2. **Paired Symmetric Extraction + Midline Auto-Split**: Add `splitPairedImageAtMidline` (with minimum-alpha valley detection along the nose bridge / center gap) in `imageProcessing.ts` and a one-click **「成对提取并中线切分」** action in `InspectorPanel.tsx` + `App.tsx` for paired left/right layers (eyelashes, irises, eyewhites, eyebrows, legs, shoes).
3. **Hierarchical Parent Layer Input**: Add optional `sourceLayerId?: string` on `SplitLayer` (`types.ts`) and a **「拆层输入源（父层剥离）」** selector in `InspectorPanel.tsx` + `App.tsx` so any layer can peel cleanly from an already-extracted parent layer instead of the cluttered full source image.
4. **Customizable 1:1 Crop Region**: Expose crop presets (`头部五官` / `领口胸前` / `腰部裙摆` / `双腿与鞋` / `脚部与鞋`) and `X / Y / 宽 / 高` controls in `InspectorPanel.tsx` when `useLocalCrop` is enabled.
5. **Phase 4.9.1 Facial Extraction Fixes**:
   - Replace conflicting single-layer prompt concatenation in `extractPairedLayersById` with a role-aware paired prompt builder (`buildPairedExtractionPrompt`) so `"erase the other eye"` clauses never erase one side's eyelashes/irises/brows.
   - Align `DEFAULT_FACE_CROP` and all `CROP_PRESETS` to exact `1:1` pixel-square aspect ratio (`w / h = 1.5` on `2:3` full-body portraits, e.g. `x: 0.32, y: 0.06, w: 0.36, h: 0.24`) to prevent aspect-ratio distortion during `1:1` fiducial extraction.
   - Default `blush` template layers to `visible: false, opacity: 60` so neutral previews match the base art without heavy pink blocks.
   - Tighten fiducial corner detector search bands (`22%` vs `38%`), vivid-neon RGB thresholds, and clamp marker erasure bounds around the detected marker centroid in `alignAndStripFiducialMarkers` so warm skin/blush pixels on `face-base` can never expand the TL red marker erasure box across the forehead/temple.

Verification (Phase 4.9):
- Static & build checks: `npm run lint` (`tsc --noEmit`) and `npm run build` (`vite build`) in `Workshop/` passed with 0 errors.
- Live Workshop end-to-end verification at `http://127.0.0.1:3475/` (`38/38` `2K` native-transparent layers persisted in `Workshop/.atelier-workspace/`, `blush` hidden at `35%` opacity):
  - `leg-r + leg-l` paired split (`x=56%`): both crossed legs intact and aligned.
  - All 5 symmetric facial pairs (`eyelash`, `iris`, `eyewhite`, `iris_highlight`, `eyebrow`) + 3 centered face layers (`face-base`, `mouth`, `nose`) re-extracted on the exact `1:1` square `头部五官` (`32%, 6%, 36%, 24%`) crop — **every single layer hit `4/4 角标锁位 (缩放 1.00×1.00, 校正 +0/+1px)`**.
  - Host-verified composite inspection (`250%` zoom, `final_step_352.png`) confirmed zero fake checkerboard, zero upper-left rectangular cutouts on `face-base` or `eyelash-r`, symmetric crisp eyelashes/irises/highlights/brows, and clean neutral mouth matching `15_mouth.png`.
- Remaining risks / next gate:
  - Export (`导出`) intentionally withheld until user visually inspects and approves the live Workshop tab (`http://127.0.0.1:3475/`); runtime rig / live animation verification will follow after user-approved export.
  - Startup sync: not applicable (Workshop-only changes).
- Commit name: pending user commit.

## Phase 4.10 — High-Thinking Extraction Engine & Publish to Public `Ortenssia/Live2D-Creator` Repository

Status: Completed.

Scope:
1. Enable `thinkingConfig: { thinkingLevel: "HIGH" }` in `Workshop/server.ts` for Gemini 3 / Nano Banana 3 layer extraction (`/api/extract-layer`) and conversational refinement (`/api/refine-image`), with automatic HTTP 400 fallback for proxies that do not recognize `thinkingConfig`.
2. Make the `isCroppedFace` (`1:1` local crop) framing rule in `/api/extract-layer` region-neutral (supporting head, collar, skirt, and feet crops cleanly without conflicting `"head/face"` text) and structure the extraction prompt cleanly around the 5-part Live2D PSD masking protocol.
3. Sync sanitized `Workshop/` sources (strictly excluding `.atelier-settings.json`, `.atelier-workspace/`, `.atelier-library/`, `dist/`, `node_modules/`, `.env`) to the user's public repository `https://github.com/Ortenssia/Live2D-Creator` (`main` branch), update `.gitignore`, verify zero leaked keys/PII and clean build, and push.

Verification (Phase 4.10):
- `npm run lint` (`tsc --noEmit`) and `npm run build` (`vite build`) in `Workshop/` passed with 0 errors.
- Staged secret/PII scan (`git grep` for API keys, tokens, private keys, and local paths) returned 0 hits; `.gitignore` explicitly excludes `.atelier-settings.json`, `.atelier-workspace/`, `.atelier-library/`, `.env*`, `dist/`, and `node_modules/`.
- Pushed cleanly to `https://github.com/Ortenssia/Live2D-Creator` (`7b302cc..d4d8155`, branch `main`), removing legacy 122 MB unreferenced `public/assets/` static files from HEAD (preserved in git history `7b302cc`).
- Remaining note: local live Workshop server (`task-2259`, port `3475`) will pick up the new `server.ts` (`ThinkingLevel.HIGH`) once restarted after the current in-flight 9-layer batch completes.
- Commit name (external repo `Ortenssia/Live2D-Creator`): `d4d8155 feat: upgrade to cross-platform Grimoire Atelier Live2D workshop` (main workspace `E:\Elaina` commit pending).

## Phase 5 — Workshop v2 Architecture Upgrade (Two-Stage Parent Peeling, Native Nano Banana 3 Presets, Chroma-Green Matte & Concise Prompt Engine)

Status: In Progress.

Scope:
1. **Model Presets & Chroma-Green Matte**:
   - Add `gemini-nano-banana-3` as a first-class recommended split model in `modelCapabilities.ts` & `DEFAULT_WORKSHOP_SETTINGS` (`2K` + native `TRANSPARENT` + `ThinkingLevel.HIGH`).
   - Add `matteMode: "white" | "chroma_green"` and `removeChromaGreenBackgroundOnCanvas` (flood-fill + edge soft ramp + green-spill desaturation) in `imageProcessing.ts` so non-transparent models (or fallback runs) use pure `#00FF00` green screen instead of white flood-fill, preserving silver hair, white lace shirts, and eye whites.
2. **Default-Off Fiducials & Concise 5-Part Prompt**:
   - Make `useFiducialMarkers` default `false` on `WorkshopSettings` (kept as an optional fallback toggle in `SettingsModal.tsx`), and skip canvas resampling in `alignAndStripFiducialMarkers` when `|scale - 1| < 1.5%` and `|shift| <= 3px` to eliminate unnecessary interpolation blur.
   - Cut `/api/extract-layer` prompt in `Workshop/server.ts` by ~60% into a clean positive-first 5-part Live2D PSD template with zero `"checkerboard"` negative tokens.
3. **Two-Stage Coarse Parent → Fine Child Peeling & Sandwich Auto-Planning**:
   - Add `isParentGroup?: boolean` (`LayerGroup`) and `isCoarseParent?: boolean` (`SplitLayer`) so Stage 1 coarse parent layers (`parent_front_hair`, `parent_head_face`, `parent_outfit`, `parent_body`, `parent_back_hair`) live in a dedicated hidden-from-composite `00_Parents` group, and Stage 2 fine layers automatically bind `sourceLayerId` to their clean parent.
   - Upgrade `/api/plan-layers` and `createStandardTemplate()` to plan two-stage parent-child hierarchies, sandwich front/back occlusion layers, and tight `1:1` `cropRegion` boxes for sub-10% accessories.
   - Upgrade `runBatchLayers` in `App.tsx` to execute checked Stage 1 parent layers BEFORE Stage 2 dependent child layers automatically, and exclude `isCoarseParent` layers from final avatar/PSD exports.
4. **Verification & Delivery**:
   - Static & build verification: `npm run lint` (`tsc --noEmit`) and `npm run build` (`vite build`) in `Workshop/` passed with 0 errors.
   - Secret/PII scan passed (`0` hits) and pushed cleanly to `https://github.com/Ortenssia/Live2D-Creator` (`d4d8155..0abd947`, branch `main`).
   - Local Workshop v2 server restarted on `http://127.0.0.1:3475/` (`task-2573`).
   - Remaining item: User took over the live browser tab (`http://127.0.0.1:3475/`) prior to the `leg-l` re-extract; awaiting user inspection/direction (`导出` still withheld).
   - Commit name (external repo `Ortenssia/Live2D-Creator`): `0abd947 feat: two-stage parent peeling, chroma-green matte, edge-correlation align & diff QA view` (main workspace `E:\Elaina` commit pending).

## Phase 6 — Sync `5a3155b` QA/Pixel-Lock Upgrades + Native Avatar ZIP Import & Expression Variant Studio

Status: Completed.

Scope:
1. **Sync `Ortenssia/Live2D-Creator@5a3155b` into `Workshop/`**:
   - Pulled `src/utils/qaInspection.ts`, updated `src/utils/imageProcessing.ts` (`preserveVisibleOriginalPixels`, `inspectOpaqueBackdrop`, `sampleSourceBackdropColor`), `src/components/{CanvasStage,InspectorPanel,LayerTreeSidebar}.tsx`, `src/App.tsx`, `src/data/presets.ts`, `src/utils/avatarExport.ts`, and `server.ts` (server-side `supportsNativeTransparent` gate, `User-Agent: aistudio-build`, 32–46 layer commercial granularity & crossed-limb screen-space trajectory planner).
   - Preserved local `Workshop` port `3470` / `tsx` launch contract and omitted the 95 MB `public/assets/casual_demo` + `public/exports` static dumps.
2. **Native Avatar ZIP Import & Expression Variant Pack**:
   - Fixed `EYE_VARIANT_PRESETS` (`"star"` → `"starry"`) in `Workshop/src/data/presets.ts` to match `elaina-rs` `motion.rs` (`jitome`, `starry`, `avert`, `closed_smug`).
   - Added `importElainaAvatarZip` (`Workshop/src/utils/avatarExport.ts`) + **「导入包」** UI trigger in `LayerTreeSidebar.tsx` to load any `.elaina-avatar.zip` directly into Workshop with all layers, bones, roles, and source preview restored.
   - Added `createExpressionVariantGroups` + `buildEyeVariantPairedPrompt` (`Workshop/src/data/presets.ts`) + one-click **「补齐表情差分」** button in `LayerTreeSidebar.tsx`, variant-aware paired eye matching in `InspectorPanel.tsx` / `App.tsx`, automatic paired-eye batching in `runBatchLayers`, and `skipPixelLock: true` for mouth/eye expression variants.
3. **Native `casual` Expression Completion & Installation**:
   - Imported `casual_elaina.elaina-avatar.zip` (41 layers, `1024×1536`) directly inside live Workshop UI (`http://127.0.0.1:3475/`), generated all 8 mouth variants (`a/i/u/e/o/smile/pout/closed`) + 4 symmetric paired eye presets (`jitome/starry/avert/closed_smug`) natively at 8-way concurrency (`57/57` ready, 0 retries), visually verified every layer in `单层 Alpha`, exported `casual.elaina-avatar.zip`, merged preserved `casual` metadata (`order: 3`, `legacy_aliases`, `lore`, `voice`, `hit_zones`), and installed into `Characters/Elaina/Avatars/casual`.

Verification Results (Phase 6):
- `npm --prefix Workshop run lint` (`tsc --noEmit`) & `npm --prefix Workshop run build` (`vite build`) — PASS (0 errors).
- Native Workshop UI export audit (`casual.elaina-avatar_2.zip`, 3.56 MB):
  - Fixed `importElainaAvatarZip` Z-order preservation (`acc_braid_bow_l` `z=38`, `acc_hairpin_l` `z=39` above front hair; `acc_back_ribbon_l` `z=3` with back hair) and corrected inverted crossed-leg/shoe Z-order (`leg_r z=4` < `shoe_r z=5` < `leg_l z=6` < `shoe_l z=7` so front crossing leg & lower front loafer sit cleanly in front of back leg & higher back loafer).
  - Swapped reference master back to canonical ash-violet-blue ruri-iro (`#403C7B` / `#4D5193`) `casual_reference_master.png`, auto-calibrated `face_blush` opacity to `0.18`, and natively re-extracted `iris_l/r` plus `jitome` / `starry` / `avert` paired eye variants (`70×51`–`76×44`, all cool ash-violet-blue matching the base art) alongside all 8 mouth variants (`36×38`–`52×40`).
  - Host-verified composite preview (`final_step_198.png`) confirmed clean front-over-back crossed legs/shoes, visible hair bow & hairpin, calibrated subtle blush, and canonical ash-violet-blue eyes.
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core infra::loader::` — PASS (`37/37`).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core renderer::` — PASS (`15/15`, 2 ignored timing fixtures).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-companion-stage` — PASS (`22/22`, including real outfit discovery & mouth/eye variant loading).
- Startup sync: not applicable (no Rust/Web binary change; desktop app loads `Characters/Elaina/Avatars/casual` directly at runtime).
- Remaining follow-up: optionally push the new native Workshop ZIP-import & expression-variant studio features back to `Ortenssia/Live2D-Creator`; live foreground lip-sync/eye-swap visual check inside the desktop pet awaits user runtime viewing.
- Commit name: pending user commit.

## Phase 6.1 — Sync Native Workshop Upgrades & Clean Legacy Assets on `Ortenssia/Live2D-Creator`

Status: Completed.

Scope:
1. Sync `Workshop/src/` native upgrades (`importElainaAvatarZip` with Z-order preservation & `soft_body -> soft_strip` normalization, `createExpressionVariantGroups`, `EYE_VARIANT_PRESETS` `"starry"` fix, variant-aware paired eye batching, `skipPixelLock` for expression variants) back to `https://github.com/Ortenssia/Live2D-Creator` (`main` branch), preserving its AI Studio-compatible `server.ts` / `package.json` port contract.
2. Remove the unreferenced ~95 MB legacy static dumps (`public/assets/casual_demo/`, `public/assets/aistudio/`, and stale inverted-Z-order `public/exports/`) from `Ortenssia/Live2D-Creator` `HEAD`.
3. Verify zero secret/PII hits, clean `npm run lint` + `npm run build`, and push to `origin/main`.

Verification Results (Phase 6.1):
- `npm --prefix Workshop run lint` (`tsc --noEmit`) & `npm --prefix Workshop run build` (`vite build`) — PASS (0 errors).
- Confirmed 0 source references to `public/assets/` or `public/exports/` in `src/`, `server.ts`, and `index.html`; deleted 66 stale static files from `HEAD`.
- Pushed cleanly to `https://github.com/Ortenssia/Live2D-Creator` (`5a3155b..18ed6ac`, branch `main`).
- Commit name (external repo `Ortenssia/Live2D-Creator`): `18ed6ac feat: native avatar zip import, expression variant studio, and cleanup legacy static dumps` (main workspace `E:\Elaina` commit: `chore(release): 1.0.0`).
