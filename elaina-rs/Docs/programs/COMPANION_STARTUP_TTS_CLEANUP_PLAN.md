# Companion Startup TTS Cleanup Plan

## Purpose

Fix two startup and voice configuration problems:

- After the loading screen hands off to the companion UI, the opening line must not be followed by an automatic idle interaction voice unless the user actually interacts or hovers long enough later.
- CosyVoice3 has been removed from the local environment and should no longer appear as a selectable or startable TTS provider/service.

## Existing Architecture Context

Documents read:

- `Docs/ENGINEERING_GUIDE.md`
  - Code changes require a written plan first.
  - Functional changes require automated gates plus a real local run when practical.
  - Production code must avoid hard-coded absolute machine paths and must keep OS behavior behind explicit compatibility boundaries.
- `Docs/reference/BACKEND_PROTOCOL.md`
  - Frontend service calls should go through `commandBus`.
  - Provider discovery and settings surfaces are registry/protocol-visible contracts.
  - Transport adapters should not own business behavior.
- `Docs/reference/architecture_layers/Service/README.md`
  - Speech synthesis belongs behind service facades.
  - Runtime-configured providers are exposed through provider descriptors.
- `Web/src/Service/README.md`
  - UI components call `commandBus`; direct Tauri invocation belongs only in `commandBus`.
- `Web/src/UI/README.md`
  - UI components should remain presentation-only.

## Current Diagnosis / Baseline

Opening-line issue:

- `Web/src/UI/LoadingScreen.tsx` calls `onAnimationEnd(openingLine)` after loading steps and typing complete.
- `Web/src/Service/useShellPanelsBinding.ts` hides the loading screen and calls `showWelcomeBubble(chosenLine)`.
- `Web/src/Service/useCompanionInteractions.ts` plays the welcome TTS, but also starts a mount-time 12-second timer that calls `triggerHoverGreeting()`.
- `triggerHoverGreeting()` plays `playInteractiveVoice("idle")`.
- `Web/src/Service/useCompanionAudio.ts` queues wav playback, so the idle wav can play immediately after the opening voice finishes.

CosyVoice3 issue:

- Local paths `Voice/Engines/CosyVoice` and `.conda/envs/CosyVoice3/python.exe` are absent.
- `Config/setting.yaml` currently uses `Style-Bert-VITS2-JPEXTRA`, so CosyVoice3 is not displayed because of the active config.
- CosyVoice3 remains registered in frontend provider presets, backend TTS service specs, local model scan output, provider catalog, provider normalization, and synthesis branches.

## Scope

In scope:

- Remove the startup-only automatic idle greeting that can queue after the opening line.
- Remove CosyVoice3 from frontend TTS provider presets, provider normalization, service ID mapping, and service labels.
- Remove CosyVoice3 from backend TTS service status/start lifecycle, model scan output, provider catalog registration, provider normalization, and synthesis dispatch.
- Keep existing GPT-SoVITS and Style-Bert-VITS2 behavior intact.

Out of scope:

- Deleting local CosyVoice3 documents, old recovery notes, or tool scripts outside `elaina-rs`.
- Removing archived references that only document historical plans.
- Redesigning the TTS service manager into dynamic disk-based discovery.
- Changing backend protocol envelope shape or adding new commands.
- Changing long-hover or mascot part-click interaction voices.

## Affected Surfaces

- `Web/src/Service/useCompanionInteractions.ts`
- `Web/src/Service/tts.ts`
- `Web/src/UI/ControlBar.tsx`
- `Web/src/UI/StatusTab.tsx`
- `crates/core/src/service/speech/tts_service_manager.rs`
- `crates/core/src/service/speech/tts_providers.rs`
- `crates/core/src/service/speech/tts.rs`
- `crates/core/src/runtime/tts_scan.rs`
- `crates/core/src/infra/providers/catalog.rs`
- `crates/core/src/infra/providers/mod.rs`
- `crates/core/src/infra/providers/tts_cosyvoice.rs`
- `start_elaina.sh`

## Constraints

- Path handling: do not introduce absolute drive/user paths in production code.
- OS compatibility: keep existing service-manager path derivation and `cfg` behavior unchanged for remaining services.
- Layer/protocol boundaries: frontend UI must continue to use service hooks and `commandBus`; backend service/provider changes must stay behind existing service and registry surfaces.
- Documentation requirements: update this plan after implementation with actual changes, verification, and remaining risks.
- Build/run/commit requirements: run targeted frontend/Rust checks where feasible; functional change should be real-run verified or record the blocker. Commit remains pending unless explicitly requested.

## Implementation Direction

1. Remove the mount-time startup idle greeting timer from `useCompanionInteractions`; keep explicit part-click and long-hover interaction voices.
2. Remove CosyVoice3 from frontend provider constants and service-label mapping.
3. Remove CosyVoice3 from backend TTS service specs and model scan output.
4. Remove CosyVoice3 from provider catalog registration and synthesis dispatch.
5. Update provider normalization error messages to list only supported providers.
6. Search for remaining active `elaina-rs` CosyVoice3 references and classify any leftovers as historical docs or out-of-scope launch compatibility.

## Verification Plan

Planned commands:

```text
rg -n "CosyVoice3|cosyvoice3|cosyvoice|CosyVoice" Web crates start_elaina.sh
npm --prefix Web run build
cargo check --workspace
```

Real-run plan:

```text
Run or launch the local app if feasible.
Scenario: start from loading screen, wait through opening line, do not interact.
Expected: no automatic idle interaction wav plays immediately after the opening line.
Scenario: open status/settings voice area.
Expected: CosyVoice3 is not listed as a selectable or startable TTS service.
```

## Rollback / Follow-up Risks

- If users still want a delayed proactive greeting after startup, reintroduce it behind a post-welcome cooldown and active-audio/status guard.
- Existing configs that still name CosyVoice3 will now fall back or fail normalization depending on the call path; a future migration could rewrite stale configs to `Style-Bert-VITS2-JPEXTRA`.
- Historical docs and root-level tooling may still mention CosyVoice3 after this scoped app cleanup.

## Result Record

Changed:

- Removed the mount-time 12-second startup idle greeting timer from `Web/src/Service/useCompanionInteractions.ts`; long-hover and part-click interaction voices remain.
- Removed CosyVoice3 from frontend TTS provider presets, normalization, service ID mapping, and service label helpers.
- Removed CosyVoice3 from backend TTS service lifecycle specs, local model scan output, provider catalog registration, provider module exports, synthesis dispatch, and supported-provider error text.
- Deleted the active `crates/core/src/infra/providers/tts_cosyvoice.rs` provider implementation.
- Removed CosyVoice3 selection, fallback, and launch branches from `start_elaina.sh`.

Verified:

- `rg -n "CosyVoice3|cosyvoice3|cosyvoice|CosyVoice" Web crates start_elaina.sh` returned no active-code matches.
- `npm --prefix Web run build` passed, including protocol, window shell, release gate, Linux compatibility, and core-boundary checks.
- `cargo check --workspace` passed. Existing warnings remain in `infra/coding_agent/tool_discovery.rs`; incremental hard-link warnings are environment/filesystem related.
- `cargo test -p elaina-core infra::providers::catalog::tests::test_build_provider_catalog` passed.

Real-run result:

- Partial. `npm.cmd --prefix Web run dev -- --host 127.0.0.1` starts Vite successfully in the foreground at `http://127.0.0.1:1420/`, but the shell tool timeout terminates the foreground process and background `Start-Process` attempts did not persist a dev server in this managed environment. Full Tauri startup audio behavior and status/settings visual verification remain not real-run verified in this turn.

Deployment or Startup sync result:

- Not performed. No Windows Tauri release build was produced, so there was no built executable to sync to Startup.

Problems encountered:

- Background Vite server startup through `Start-Process` exited without retaining a listening process or logs, even though the same Vite command starts successfully in the foreground.

Remaining risks/follow-up:

- Existing user configs naming CosyVoice3 will now be treated as unsupported by backend normalization and will fall back to Style-Bert service ID on the frontend mapping path. A future config migration could rewrite stale CosyVoice3 values to `Style-Bert-VITS2-JPEXTRA`.
- Historical documentation under `Docs/programs/TTS_COMPLETE_UTTERANCE_FIX_PLAN.md` still mentions GPT-SoVITS/CosyVoice as prior context; root-level tooling/docs outside `elaina-rs` remain out of this scoped cleanup.
- Full app/Tauri real-run verification is still needed to observe the opening-line handoff and confirm no idle wav plays immediately afterward.

Commit:

- This commit: `fix: remove startup idle voice and retired cosyvoice tts`
