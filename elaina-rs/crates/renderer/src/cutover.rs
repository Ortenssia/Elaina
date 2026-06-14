//! Native-default cutover gate (Slice 10).
//!
//! This module centralizes the evidence-gated cutover from `legacy_web`
//! (default) to `native_wgpu` (default). It is **wiring only**: it does not
//! flip the default and does not remove any legacy code. The maintainer flips
//! `CUTOVER_ACCEPTED` to `true` only after recording acceptance evidence for
//! every Slice 4–9 item on real hardware, per the planning record's
//! prerequisites:
//!
//! - Native backend passes all required Windows and Linux acceptance scenarios.
//! - Performance budgets close (≥70% lower combined renderer-path CPU time on
//!   the same machine, bounded memory, no continuous presents while hidden).
//! - Native renderer has completed an agreed soak period with bounded memory
//!   and no restart storm.
//! - Legacy fallback has been exercised from a native failure.
//!
//! Until `CUTOVER_ACCEPTED` is `true`:
//! - `effective_default_backend()` returns `legacy_web`;
//! - the legacy realtime Canvas, geometry polling, hit-test polling, and
//!   React mouth-frame updates remain in place;
//! - `legacy_removal_targets()` describes what *may* be removed only after the
//!   flip — it never deletes anything itself.

/// The single evidence-gated cutover switch. **Default `false`.** The
/// maintainer flips this to `true` in a dedicated commit that also records the
/// acceptance evidence in the planning record's Result Record.
pub const CUTOVER_ACCEPTED: bool = false;

/// Effective default backend. Returns `native_wgpu` only when the cutover is
/// accepted AND the `platform` cargo feature (the wgpu/winit surface) is
/// compiled in. The Tauri shell's separate `native-renderer` feature is the
/// final gate; this renderer-side check only confirms the GPU surface is
/// present.
pub fn effective_default_backend() -> &'static str {
    if CUTOVER_ACCEPTED && cfg!(feature = "platform") {
        "native_wgpu"
    } else {
        "legacy_web"
    }
}

/// Whether the cutover has been accepted (recorded for diagnostics).
pub fn cutover_accepted() -> bool {
    CUTOVER_ACCEPTED
}

/// The legacy realtime surfaces that *may* be removed once the cutover is
/// accepted. Descriptive only; this function never deletes anything. The
/// maintainer's cutover commit removes these in lockstep with flipping
/// `CUTOVER_ACCEPTED`.
///
/// Mirrors the planning record's "Expected migration/removal surfaces after
/// acceptance" list.
pub fn legacy_removal_targets() -> &'static [&'static str] {
    &[
        // Frontend realtime Canvas.
        "Web/src/components/MascotCanvas.tsx",
        "Web/src/components/MascotCanvas/",
        // Frontend geometry sync.
        "Web/src/Renderer/RenderObjectSync.ts",
        "Web/src/Renderer/useToolbarRenderSync.ts",
        // Legacy renderer-specific hit-region registry portions.
        "Web/src/Renderer/HitRegionRegistry.ts (legacy renderer portions)",
        // The 35 ms renderer hit-test polling path in the Tauri shell.
        "crates/tauri/src/lib.rs (35 ms hit-test polling loop)",
        // Renderer geometry synchronization.
        "crates/tauri/src/commands/window.rs (renderer geometry sync)",
        // Per-audio-frame React mouth openness.
        "Web/src/Service/useCompanionAudio.ts (React mouth-frame updates)",
    ]
}

/// The acceptance prerequisites the maintainer must close before flipping
/// `CUTOVER_ACCEPTED`. Descriptive; surfaced in diagnostics.
pub fn cutover_prerequisites() -> &'static [&'static str] {
    &[
        "Native backend passes all required Windows and Linux acceptance scenarios",
        "Performance budgets close (idle CPU >=70% lower, bounded memory, no hidden presents)",
        "Native renderer completed an agreed soak with bounded memory and no restart storm",
        "Legacy fallback exercised from a native failure",
        "Native bubble/interaction/speech/diagnostics sufficient to close the realtime WebView path",
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cutover_not_accepted_by_default() {
        assert!(!cutover_accepted());
        // Until accepted, the effective default stays legacy_web even with the
        // feature compiled in.
        assert_eq!(effective_default_backend(), "legacy_web");
    }

    #[test]
    fn removal_targets_are_descriptive_only() {
        let targets = legacy_removal_targets();
        // The list is non-empty and references concrete surfaces.
        assert!(!targets.is_empty());
        assert!(targets.iter().any(|t| t.contains("MascotCanvas")));
        assert!(targets.iter().any(|t| t.contains("35 ms")));
    }

    #[test]
    fn prerequisites_list_all_gates() {
        let prereqs = cutover_prerequisites();
        assert!(prereqs.iter().any(|p| p.contains("Windows and Linux")));
        assert!(prereqs.iter().any(|p| p.contains("70%")));
        assert!(prereqs.iter().any(|p| p.contains("soak")));
        assert!(prereqs.iter().any(|p| p.contains("fallback")));
    }
}
