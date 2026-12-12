# Avatar Rig v4 & Unified Animation Refactor Plan

Authoritative contract: [CHARACTER_RIG_SPEC.md](../reference/CHARACTER_RIG_SPEC.md).

## Objective

Replace the scattered, substring-guessing `Clothing/<name>/<name>.psd` +
`*_cache_v3` asset pipeline and duplicated Rust/TS rig logic with a clean,
strong-contract, Agent-first `Characters/<char>/Avatars/` architecture that
serves both Desktop Companion (`companion-stage` D3D11/wgpu) and VN Theater
(`TheaterWindow`), fixes sleeve pivot tearing, cloak rigidity, and mouth
lip-sync lag, and prepares a pluggable `backend` boundary for future flagship
`.moc3` models.

## Milestones

### M1 — Spec, Schema, Offline Migration & Agent Validator (Zero Runtime Downtime)

Status: Completed & verified (2026-12-11).

Scope:
1. Author [CHARACTER_RIG_SPEC.md](../reference/CHARACTER_RIG_SPEC.md) and
   register it in [STATUS.md](../STATUS.md) and [ENGINEERING_GUIDE.md](../ENGINEERING_GUIDE.md).
2. Create JSON Schema `Tool/avatar/schema/avatar_manifest.v4.schema.json`.
3. Implement `Tool/avatar/migrate_clothing_to_avatars.py` to convert all 13
   existing outfits under `Characters/Elaina/Clothing/` plus `expressions.yaml`
   into `Characters/Elaina/Avatars/` (`expressions.json` + 13 self-contained
   `<avatar_id>/manifest.json` + `assets/`), computing accurate shared bone
   pivots (`feet`, `torso`, `waist`, `neck`, `head`, `shoulder_l`, `shoulder_r`),
   explicit `role`/`side`/`bone`/`hit_zone`, `soft_strip` deformers (including
   waist-pinned cloak deformation for `classic`), and `variants` (`mouth`,
   `eye`, `blush`).
4. Implement `Tool/avatar/validate_avatar.py` checking schema compliance,
   referenced file existence, bone DAG acyclicity, paired L/R coordinate
   chirality, and generating a visual diagnostic sheet (skeleton pivot overlay +
   4-expression face strip) for Agent verification.
5. Keep `Characters/Elaina/Clothing/` untouched during M1 so the currently
   deployed runtime continues working without interruption until M2 flips over.

Verification Results (M1):
- `uvx ruff check Tool/avatar` — PASS (0 warnings/errors).
- `Tool/avatar/migrate_clothing_to_avatars.py --character-dir Characters/Elaina` — PASS (migrated all 13 outfits + `Characters/Elaina/Avatars/expressions.json`).
- `Tool/avatar/validate_avatar.py --all --strict` — PASS (13/13 avatars: `0 errors, 0 warnings`, incl. JSON Schema v4, file integrity, bone DAG acyclicity, and paired L/R chirality).
- Visual diagnostic sheet (`classic_v4_diagnostic.png`) verified: shared `shoulder_l`/`shoulder_r`, `neck`, `torso`, `waist`, and `feet` pivots land cleanly on anatomical joints; `normal`, `jitome+pout`, `starry+a+blush` (artist-drawn `blush`), and `closed_smug+smile` composite cleanly with zero ghosting.
- `npm --prefix elaina-rs/Web run check:docs` — PASS (180 links in 48 files).
- `.gitignore` updated so `Characters/Elaina/Avatars/expressions.json` and `Characters/Elaina/Avatars/*/manifest.json` are tracked in Git while `Characters/Elaina/Avatars/*/assets/` stays gitignored for HF backup.
- Runtime impact: zero (legacy `Clothing/` remains intact until M2).

### M2 — Strong-Contract Runtime, Shared FK Skeleton & `Avatars/` Cutover

Status: Completed, verified, and deployed (`Startup/elaina-tauri-debug.exe`, 2026-12-11).

Changed:
1. **`elaina-companion-stage` (`crates/companion-stage/src/{layout.rs,mask.rs,motion.rs,main.rs}`)**:
   - Replaced legacy `RawMascotLayout` and all `classify_layer` / `classify_layer_part` substring heuristics with strict `AvatarManifestV4` (`schema_version == 4`), topological bone DAG builder (`RigBone` + `BoneKind`), explicit `LayerRole`/`LayerSide`/`HitZoneKind`/`DeformerSpec`, and `EyeVariantMode` (`Composite` | `IrisOnly`).
   - Implemented universal parent-child 2D FK solver `evaluate_bone_world_matrices()` (`feet -> torso -> waist / neck -> head / shoulder_l / shoulder_r / optional elbow_l/r`), locking `arm_hand`, `sleeve_front`, and `sleeve_back` onto one shared shoulder pivot (eliminating sleeve tearing).
   - Wired artist-drawn `variants.blush` layer loading (`visible_by_default: false`, `is_blush_variant: true`) driven directly by `motion.blush_intensity * blush_max_opacity`, excluded from `AlphaMask`.
2. **`elaina-core` (`crates/core/src/{infra/loader/{character.rs,outfit_profile.rs,persona.rs,paths.rs},renderer/{load_layout.rs,resource.rs},runtime/settings/config.rs,service/agent/tools.rs}`)**:
   - Switched character discovery, wardrobe metadata, outfit lore/voice read & atomic write, skin validation, and agent `change_skin` from `Clothing/` + `wardrobe.yaml` + fake `.psd` paths to `Characters/<char>/Avatars/*/manifest.json` + `Avatars/expressions.json`.
   - Added `resolve_avatar_dir_in()` legacy alias fallback (`legacy_aliases`) so existing `Clothing/*.psd` config values normalize smoothly to canonical `Avatars/<id>`.
   - Emitted normalized `MascotLayout` v4 (including `bones`, explicit `role`/`side`/`bone`/`hit_zone`/`deformer`, `eye_variant_mode`, `blush_layer`, `expressions`) as Rust's single source of truth for WebView.
   - Updated local `Config/setting.yaml` to `skin: Avatars/classic`.
3. **Web Frontend (`Web/src/components/{MascotCanvas.tsx,MascotCanvas/MascotDrawing.ts}`, `Web/src/UI/Settings/SettingsTabAppearance.tsx`)**:
   - Deleted `HEAD_KEYWORDS`, `BODY_KEYWORDS`, and all filename substring heuristics in `MascotCanvas.tsx`; now consumes Rust-emitted `bones`, `role`, `side`, `bone`, `eye_variant_mode`, and `blush_layer` directly, using shared shoulder pivots and artist blush layers on Canvas 2D too.
   - Updated `resolveModelLayoutPath()` to `manifest.json` and Wardrobe `previewImgPath` to `Avatars/<id>/assets/preview.png`.

Verification Results (M2):
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-companion-stage` — PASS (`17/17`, incl. shared FK shoulder matrix equality across `arm_hand_l`/`arm_sleeve_front_l`/`arm_sleeve_back_l`, artist blush opacity tracking, and real `Characters/Elaina/Avatars/classic/manifest.json` load + `AlphaMask`).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core infra::loader::` — PASS (`37/37`).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core renderer::` — PASS (`8/8`, 2 local timing fixtures ignored).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core runtime::settings::config::tests` — PASS (`3/3`).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core service::agent::tools::tests` — PASS (`3/3`).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-tauri --lib` — PASS (`31/31`).
- `npm --prefix elaina-rs/Web run build` (all 14 gates + `tsc` + `vite build`) — PASS.
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`55.4 MB`, SHA-256 `92504914C1A7B1D2901F27B5B29381D895B59BD46BADB2B78862AEE504194894`) — PASS.
- Startup sync: `deployed`.
- Legacy cleanup note: `Characters/Elaina/Clothing/` (which contains raw `.psd` files) is no longer read by the runtime and was intentionally preserved pending explicit user confirmation before deletion.
- Remaining visual check: live desktop verification of `Avatars/classic` sleeve alignment, artist blush, and Wardrobe switching; M3 (partitioned cloak soft-mesh + zero-lag lip-sync) next.

### M3 — Partitioned Cloak Soft-Mesh & Zero-Lag Native Lip-Sync

Status: Completed, verified, and deployed (`Startup/elaina-tauri-debug.exe`, 2026-12-11).

Changed:
1. **Partitioned `soft_strip` Cloth/Cloak/Sleeve/Ribbon Physics & Shaders**:
   - `crates/companion-stage/src/motion.rs`: added distinct second-order spring physics channels for `cloak` (`k=16.5, d=4.4`), `ribbon` (`k=44.0, d=6.4`), and `sleeve_left`/`sleeve_right` (`k=30.0, d=6.8`, coupled to arm angular velocity) with touch/cursor-brush/drag impulses; exposed `pin_top_v` and `flutter_gain` on `LayerDrawParams` from `DeformerSpec::SoftStrip`.
   - `crates/companion-stage/src/{d3d11_renderer.rs,shader.hlsl,renderer.rs,shader.wgsl}`: extended 16-byte-aligned `LayerUniforms` (80 bytes: `params.w = pin_top_v`, `deform.x = flutter_gain`), upgraded `soft_mesh` grid to `6×12`, and implemented partitioned vertex deformation (`free_t = saturate((uv.y - pin_top_v) / max(1.0 - pin_top_v, 0.001))`) with quadratic sway + edge-amplified multi-harmonic hem flutter so full-length cloaks keep shoulders rigidly pinned while the lower hem flows organically across both D3D11 and wgpu.
   - `Web/src/components/{MascotCanvas.tsx,MascotCanvas/MotionController.ts}`: added `cloak`/`ribbon` spring channels and partitioned 6-strip lower-hem Canvas 2D rendering for `soft_strip` layers with `pin_top_v > 0.05` (keeping Canvas 2D / VN Theater cloak shoulders locked too).
2. **Zero-Lag Audio-Authoritative Lip-Sync (`open + form` + Native Rust WAV Timeline)**:
   - `crates/companion-stage/src/audio.rs`: added 60 Hz (`16 ms`) `LipSyncTimeline` extraction and linear-interpolated `(open, form)` sampling from PCM/float WAV files.
   - `crates/companion-stage/src/motion.rs`: added `step_with_audio_state(dt, audio_mouth, audio_active)` with snappy audio attack/release/form response (`14ms / 30ms / 32ms`) and strict suppression of synthetic text syllables while `audio_active` is true.
   - `crates/companion-stage/src/embedded.rs` & `crates/tauri/src/native_stage.rs`: extended `NativeMascotStageSyncPayload` / `EmbeddedStageUpdate` / `SharedControl` with optional `mouth_form`, `audio_active`, `audio_wav_path`, and `audio_playback_nonce`; local `.wav` clips load and sample `LipSyncTimeline` directly inside the native D3D11 render loop (0 per-frame IPC, full VSync), with 60 Hz `(mouth_open, mouth_form)` fallback for non-WAV streams.
   - `Web/src/Service/{mouthSignal.ts,useCompanionAudio.ts,commandBus.ts}`, `Web/src/components/MascotCanvas.tsx`, `Web/src/UI/CompanionStage.tsx`: added non-breaking `readPlaybackState` / `setPlaybackState` / `subscribe` hooks on `mouthSignal`, triggered timeline sync on exact `audio.onplaying`, replaced the `33ms setInterval` with event-driven / 60 Hz `rAF` forwarding (0 timers/IPCs when idle or during native WAV timeline playback), and restricted synthetic `speechText` fallback strictly to muted (`!voiceEnabled`) mode.

Verification Results (M3):
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-companion-stage` — PASS (`20/20`, incl. `timeline_60hz_interpolates_and_completes_cleanly`, `audio_lip_sync_responds_rapidly_tracks_vowel_form_and_suppresses_text_fallback`, and `partitioned_soft_strip_channels_and_pin_top_v_propagate_for_cloak_and_ribbon`).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-tauri --lib` — PASS (`31/31`).
- `cargo check --manifest-path elaina-rs/Cargo.toml --workspace` — PASS (all 4 workspace crates).
- `npm --prefix elaina-rs/Web run build` (all 14 gates + `tsc` + `vite build`) — PASS.
- `npm --prefix elaina-rs/Web run check:docs` — PASS (`180 links in 48 files`).
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`55.4 MB`, SHA-256 `2787435F8921C53BB16F2AA0AA4724C26F1CF0D15465836DFF9151EC87D3FB3D`) — PASS.
- Startup sync: `deployed`.
- Remaining visual/subjective check: live desktop run to inspect `Avatars/classic` cloak hem motion amplitude/flutter feel and live TTS lip-sync timing; legacy `Characters/Elaina/Clothing/` remains preserved pending explicit user confirmation before cleanup.

### M3 Follow-up — Offline Migrator `*wear -> ear` Bugfix & Spatial Anatomical Validation

Status: Completed & verified (2026-12-11).

Changed:
1. [migrate_clothing_to_avatars.py](../../../Tool/avatar/migrate_clothing_to_avatars.py): replaced `"ear" in low` with word-boundary regex `re.search(r"(?:^|[^a-z])ears?(?:$|[^a-z])", low)`, added explicit handling for `earwear` (`accessory` on `head` with `ribbon` soft-strip) and `neckwear` (`accessory` on `torso`), and hid tiny stray PSD corner specks (`<=32×32` located >3× face size away from `face`, such as `bookstore`'s `(2532, 2530)` `ears-l` corner dot) so they cannot distort bounds or break validation.
2. [validate_avatar.py](../../../Tool/avatar/validate_avatar.py): added anatomical spatial checks against the `face` bounding box (facial roles must remain near `face` and within `1.6×` face height; non-hair `head`-bound layers cannot lie far below face bottom; `footwear`/`leg` must lie below face bottom; `skirt`/`cloak` cannot bind to `head`/`neck`).
3. Re-migrated all 13 `Characters/Elaina/Avatars/*/manifest.json` packages (restoring proper `cloak`/`skirt`/`topwear`/`footwear`/`arm`/`accessory` roles, bones, and `soft_strip` deformers across all 13 outfits).

Verification Results (M3 Follow-up):
- Pre-fix validation on `classic`: confirmed new spatial check catches all 18 errors from the old `*wear -> ear` bug.
- `uv run ... Tool/avatar/migrate_clothing_to_avatars.py --character-dir Characters/Elaina` — PASS (13/13 migrated).
- `uv run ... Tool/avatar/validate_avatar.py --all --strict` — PASS (**13/13 avatars: 0 errors, 0 warnings**).
- `uvx ruff check Tool/avatar` — PASS (0 errors).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-companion-stage` — PASS (`20/20`, incl. real `Characters/Elaina/Avatars/classic/manifest.json` load + `AlphaMask`).
- Startup sync: `not required` (no Rust/Web binary changes; `Startup/elaina-tauri-debug.exe` loads updated `Characters/Elaina/Avatars/*/manifest.json` directly from disk).

### M3 Follow-up 2 — FK Head-to-Neck Vertical Detachment Fix

Status: Completed, verified, and deployed (`Startup/elaina-tauri-debug.exe`, 2026-12-11).

Root Cause:
- In `crates/companion-stage/src/motion.rs::evaluate_bone_world_matrices()`, `BoneKind::Neck` is a child of `BoneKind::Torso`, so it already inherits `Torso`'s `breath_scale_y` lift (`~12.8px`) and `motion.body_y` translation (`up to -8.5px`). Adding `upper_rise_y` (`-11.5px..-16.6px`) and absolute `motion.head_y` (`up to -10.5px`) a second time inside `BoneKind::Neck` separated the head upward from the neck by up to `~27px`, exceeding chin-to-neck overlap and exposing a visible gap across the neck.

Changed:
1. `crates/companion-stage/src/motion.rs`: removed redundant `upper_rise_y` from `BoneKind::Neck`, drove `BoneKind::Neck` only by the relative delta `(motion.head_y - motion.body_y)` clamped to `[-face_height * 0.009, face_height * 0.045]`, and added unit test `fk_head_never_detaches_from_neck_under_peak_breath_and_upward_gestures`.
2. `Web/src/components/MascotCanvas.tsx`: mirrored the relative upward head offset clamp on the Canvas 2D fallback path.

Verification Results (M3 Follow-up 2):
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-companion-stage` — PASS (`21/21`, incl. `fk_head_never_detaches_from_neck_under_peak_breath_and_upward_gestures`: `face` retains `>= 48px` of its `52px` rest overlap over `neck` even at `breath_expand = 1.45` + extreme upward gesture).
- `npm --prefix elaina-rs/Web run build` (all 14 gates + `tsc` + `vite build`) — PASS.
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`55.4 MB`, SHA-256 `4249658D270AA6D6A7567F0950A8CEDF57A8080FD9DDB05CE7E5F4B92C97DCB9`) — PASS.
- Startup sync: `deployed`.

### M3 Follow-up 3 — Native Stage Visibility/Z-Order Hardening, Closed-Eye Mood Auto-Decay & Status Recovery

Status: Completed, verified, and deployed (`Startup/elaina-tauri-debug.exe`, 2026-12-11).

Changed:
1. `Web/src/components/MascotCanvas.tsx`: kept native stage `visible: true` while mounted (relying on Rust Win32 `IsWindowVisible && !IsIconic` + `in_place_modal_open` + unmount `hideNativeMascotStage` instead of flaky WebView2 `document.hidden`/`IntersectionObserver` triggers).
2. `crates/companion-stage/src/embedded.rs`: committed DirectComposition on hidden->visible transitions and re-verified `WS_EX_TOPMOST` parity after `SetWindowPos`.
3. `crates/companion-stage/src/motion.rs` & `Web/src/components/MascotCanvas/MotionController.ts`: auto-decayed `active_mood` back to `"Normal"` once `mood_hold_until` expires even if `incoming_mood` stays on the previous mood, shortened `"Smug"` (`closed_smug`) hold from `25s` to `7.5s`, and added unit test `smug_closed_eyes_auto_decay_back_to_normal_without_explicit_reset`.
4. `Web/src/Service/objectRuntimeState.ts`: reset `statusText: "ready"` when a dialogue turn finishes cleanly with no active dialogue or speech operations.

Verification Results (M3 Follow-up 3):
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-companion-stage` — PASS (`22/22`, incl. `smug_closed_eyes_auto_decay_back_to_normal_without_explicit_reset`).
- `npm --prefix elaina-rs/Web run build` (all 14 gates + `tsc` + `vite build`) — PASS.
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`55.4 MB`, SHA-256 `EF2CC4B69162DCADEAE5930A0FF3FF008D689C593BF31B2D8B42916CC1107651`) — PASS.
- Startup sync: `deployed`.

### Post-M3 Cleanup — Strip Version Tags (`v4` / `schema_version`) From Avatar Format

Status: Completed, verified, and deployed (`Startup/elaina-tauri-debug.exe`, 2026-12-11).

Changed:
1. Renamed `Tool/avatar/schema/avatar_manifest.v4.schema.json` to `Tool/avatar/schema/avatar_manifest.schema.json` and dropped `schema_version` from the schema, `Tool/avatar/{migrate_clothing_to_avatars.py,validate_avatar.py}`, `CHARACTER_RIG_SPEC.md`, and all 13 generated `Characters/Elaina/Avatars/*/manifest.json` + `expressions.json`.
2. Removed `V4` struct/function suffixes and `schema_version` checks across `elaina-companion-stage/src/layout.rs`, `elaina-core/src/{infra/loader/{character.rs,outfit_profile.rs},renderer/{load_layout.rs,resource.rs}}`, and `Web/src/components/{MascotCanvas.tsx,MascotCanvas/MascotDrawing.ts}`.

Verification Results (Post-M3 Cleanup):
- `Tool/avatar/migrate_clothing_to_avatars.py --character-dir Characters/Elaina` — PASS (13/13 pure manifests).
- `Tool/avatar/validate_avatar.py --all --strict` — PASS (**13/13 avatars: 0 errors, 0 warnings**).
- `uvx ruff check Tool/avatar` — PASS (0 errors).
- `cargo test -p elaina-companion-stage` (`22/22`), `elaina-core infra::loader::` (`37/37`), `elaina-core renderer::` (`8/8`) — PASS.
- `npm --prefix elaina-rs/Web run build` (all 14 gates + `check:docs` 182 links) — PASS.
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`55.4 MB`, SHA-256 `79B8FA9CCF541360D2B4D05A7733BCCDEEC03C1078898D67CCE6B2B254EF3B2D`) — PASS.
- Startup sync: `deployed`.

### Post-M3 Wardrobe Sync — Prune 9 Eliminated Outfits From `Avatars/` and `wardrobe.yaml`

Status: Completed.

Scope:
1. Sync `Characters/Elaina/Avatars/` with the 4 kept outfits in `Characters/Elaina/Clothing/` (`经典/classic`, `海风/sea_breeze`, `露肩/off_shoulder`, `私服/casual`): delete the 9 eliminated avatar directories (`autumn_outing`, `bookstore`, `cafe`, `evening`, `lavender`, `modern_city`, `school_uniform`, `spring_outing`, `swimsuit`) and re-index `order` (`0..3`) on the 4 remaining manifests.
2. Prune `Characters/Elaina/Clothing/wardrobe.yaml` to the same 4 entries (`classic`, `sea_breeze`, `off_shoulder`, `casual`). Keep `Characters/Elaina/Settei/settei.yaml` scene-generation overlays intact (tested by `elaina-core` `settei` tests).
3. Verify with `cargo test -p elaina-core infra::loader::`, `cargo test -p elaina-core renderer::`, and manifest asset integrity check.

Verification Results (Wardrobe Sync):
- `Characters/Elaina/Avatars/` now contains exactly 4 avatar directories (`classic` order 0, `sea_breeze` order 1, `off_shoulder` order 2, `casual` order 3) + `expressions.json`; `Characters/Elaina/Clothing/wardrobe.yaml` pruned to the matching 4 entries.
- `Config/setting.yaml` points to `Avatars/classic` (valid kept outfit).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core infra::loader::` — PASS (`37/37`, including `test_load_character_descriptor` and `loads_real_elaina_settei_and_routes_dual_states_skins_and_empty_backdrop`).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core renderer::` — PASS (`15/15`, 2 ignored timing fixtures).
- Startup sync: not applicable (data/config assets only, no Rust/Web binary change).
- Commit name: pending user commit.

### Post-M3 Default Avatar — Promote Original `casual` (私服) to Bundled Out-of-the-Box Default

Status: Completed.

Scope:
1. Re-index `Characters/Elaina/Avatars/*/manifest.json` `order` so original `casual` (`私服`) is the canonical default (`casual: 0`, `classic: 1`, `sea_breeze: 2`, `off_shoulder: 3`).
2. Set `elaina-rs/crates/core/src/infra/loader/defaults/setting.yaml` `companion.skin` to `Avatars/casual`.
3. Update `.gitignore` so ONLY `Characters/Elaina/Avatars/expressions.json` and the complete `Characters/Elaina/Avatars/casual/**` asset bundle (excluding runtime `.elaina_stage_cache*.bin`) are tracked in public git, avoiding broken manifest-only stubs for unbundled skins (`classic`, `sea_breeze`, `off_shoulder`) on fresh clones.
4. Bundle `Characters/Elaina/Avatars/expressions.json` and `Characters/Elaina/Avatars/casual/` (`manifest.json`, `assets/preview.png`, `assets/{layers,mouth,eye}/*.png`) in `elaina-rs/crates/tauri/tauri.conf.json` `bundle.resources` so installed NSIS builds seed `casual` automatically via `seed_writable_defaults_between`.
5. Verify with `cargo test` (`elaina-core`, `elaina-companion-stage`), `cargo check -p elaina-tauri`, `npm --prefix elaina-rs/Web run check:docs`, and `git status` visibility check.

Verification Results (Default Avatar):
- `git status --short --untracked-files=all Characters/Elaina/Avatars` exposes exactly **60** files (`expressions.json`, `casual/manifest.json`, `casual/assets/preview.png`, 41 layer PNGs, 8 mouth PNGs, 8 eye PNGs); zero unbundled skins (`classic`/`sea_breeze`/`off_shoulder`) and zero `.elaina_stage_cache*.bin` leak into git.
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core infra::loader::` — PASS (`37/37`, including `installed_mode_decouples_resource_dir_from_writable_app_data_and_seeds_once` and `list_available_skins_discovers_avatars_ordered_by_manifest_order`).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core renderer::` — PASS (`15/15`, 2 ignored timing fixtures).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-companion-stage` — PASS (`22/22`).
- `cargo check --manifest-path elaina-rs/Cargo.toml -p elaina-tauri` — PASS (validates Tauri v2 `bundle.resources` map and globs).
- `npm --prefix elaina-rs/Web run check:docs` — PASS (`187 links in 50 files`).
- Remaining runtime verification: NSIS installer (`Elaina_1.0.0_x64-setup.exe`, 13.33 MB, SHA-256 `DDD8B5908919F847B955A6477C169086D3E278AA654F9329659BA44F4A338438`) built and `installer.nsi` verified exact `Characters\Elaina\Avatars\casual\assets\{layers,mouth,eye}\*.png` layout; live clean-machine visual acceptance belongs to user verification.
- Startup sync: release NSIS installer built & verified.
- Commit name: `chore(release): 1.0.0`.

## Compatibility & Risk

- **Cross-Platform**: All paths use `Path`/`PathBuf` relative helpers; D3D11
  soft-mesh shader changes must stay in parity with wgpu WGSL and Canvas 2D.
- **User Config Migration**: Existing local `Config/setting.yaml` values such as
  `Clothing/经典/经典.psd` or `Clothing/私服/私服.psd` must automatically resolve
  to the new `avatar_id` (`classic`, `casual`, etc.) in M2 without breaking
  startup.
- **Backup Integrity**: Before retiring `Characters/Elaina/Clothing/` in M2,
  confirm `Characters/Elaina/Avatars/*/assets/` preserves every active sprite
  and update `Tool/backup/` manifests accordingly.
