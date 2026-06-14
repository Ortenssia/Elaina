//! Transport-neutral embeddable `RendererCore`.
//!
//! This crate owns renderer-local scene state, the animation clock, frame
//! scheduling decisions, metrics, faults, and the lifecycle host-callback
//! surface. It deliberately does **not** depend on Tauri, child-process APIs,
//! the renderer-protocol *transport*, GPU crates (`wgpu`), or platform-window
//! crates (`winit`). Those arrive in later slices behind explicit adapters.
//!
//! The deployment-neutral core is what makes both the supervised-process host
//! (`elaina-renderer-app`) and a future in-process embedded host share the same
//! scene, animation, asset, and (later) GPU code.
//!
//! See:
//! - `Docs/programs/NATIVE_REALTIME_RENDERER_EXECUTION_PLAN.md`
//! - `Docs/reference/RENDERER_DEPENDENCY_POLICY.md`

pub mod animation;
pub mod audio;
pub mod clock;
pub mod cutover;
pub mod fault;
pub mod host;
pub mod input;
pub mod metrics;
pub mod scene;
pub mod text;
// Cross-platform GPU + window platform adapter. Feature-gated behind
// `platform` so the lifecycle/protocol surface stays light when the host does
// not need a real window (e.g. diagnostic_standalone, tests).
#[cfg(feature = "platform")]
pub mod platform;
#[cfg(feature = "platform")]
pub mod platform_audio;
#[cfg(feature = "platform")]
pub mod platform_input;
// GPU scene resource planning and sprite batching. Feature-gated behind
// `platform` because it depends on the bundle + GPU resource contract; the
// pure animation/parameter model in `animation` stays always-on.
#[cfg(feature = "platform")]
pub mod gpu;
#[cfg(feature = "platform")]
pub mod native_window;

pub use clock::{Clock, ClockInstant};
pub use fault::{Fault, FaultCode, FaultSeverity};
pub use host::{HostCallback, NullHost};
pub use metrics::{FrameMetrics, MetricsAccumulator};
pub use scene::{Scene, SceneState};

/// The embeddable renderer core.
///
/// `RendererCore` is generic over a [`HostCallback`] so the same implementation
/// serves a process host, an embedded test harness, and (later) a Tauri
/// supervisor. It does not perform IO; the host drives it.
pub struct RendererCore<H: HostCallback = NullHost> {
    host: H,
    clock: Clock,
    scene: Scene,
    metrics: MetricsAccumulator,
    /// Retained for Slice 5's adaptive scheduler; reported via metrics today.
    #[allow(dead_code)]
    frame_budget_ms: f64,
    state: CoreState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoreState {
    /// Constructed but not yet handed a scene or capability snapshot.
    Uninitialized,
    /// Running normally.
    Running,
    /// A recoverable fault is being retried within budget.
    Recovering,
    /// Shutdown requested or completed.
    Shutdown,
}

impl<H: HostCallback> RendererCore<H> {
    /// Construct a core with the given host callback and a target frame
    /// budget. The frame budget is the worst-case steady-state frame time in
    /// milliseconds before the scheduler reports a long frame.
    pub fn new(host: H, frame_budget_ms: f64) -> Self {
        Self {
            host,
            clock: Clock::start(),
            scene: Scene::default(),
            metrics: MetricsAccumulator::new(frame_budget_ms),
            frame_budget_ms,
            state: CoreState::Uninitialized,
        }
    }

    /// Borrow the host callback. Used by the host to inject side effects
    /// (events, metrics forwarding) without the core performing IO.
    pub fn host(&self) -> &H {
        &self.host
    }

    /// Borrow the clock.
    pub fn clock(&self) -> &Clock {
        &self.clock
    }

    /// Borrow the scene.
    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// Mutably borrow the scene.
    pub fn scene_mut(&mut self) -> &mut Scene {
        &mut self.scene
    }

    /// Borrow the metrics accumulator.
    pub fn metrics(&self) -> &MetricsAccumulator {
        &self.metrics
    }

    /// Current core state.
    pub fn state(&self) -> CoreState {
        self.state
    }

    /// Advance the core by one logical tick. Returns the wall duration of the
    /// tick in milliseconds. The host calls this on the scheduler; the core
    /// does not sleep or busy-spin.
    ///
    /// This slice records the tick and updates metrics only. Character
    /// rendering arrives in later slices.
    pub fn tick(&mut self) -> f64 {
        let now = self.clock.now();
        let frame_ms = self.clock.tick_delta_ms(now);
        self.metrics.record_frame(frame_ms);
        if self.state == CoreState::Uninitialized {
            self.state = CoreState::Running;
        }
        frame_ms
    }

    /// Apply a fault. Recoverable faults are counted against the host's retry
    /// budget; fatal faults transition the core to shutdown and ask the host
    /// to report a structured `FatalFault` event.
    pub fn report_fault(&mut self, fault: Fault) {
        let severity = fault.severity;
        self.host.on_fault(&fault);
        match severity {
            FaultSeverity::Recoverable => {
                self.state = CoreState::Recovering;
            }
            FaultSeverity::Fatal => {
                self.state = CoreState::Shutdown;
            }
        }
    }

    /// Request a clean shutdown. The host is notified and the core transitions
    /// to `Shutdown`.
    pub fn shutdown(&mut self, reason: &str) {
        self.state = CoreState::Shutdown;
        self.host.on_shutdown(reason);
    }

    /// Take a metrics snapshot suitable for the protocol `Metrics` event.
    pub fn metrics_snapshot(&self) -> FrameMetrics {
        self.metrics.snapshot()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use host::CountingHost;

    #[test]
    fn core_ticks_and_records_metrics() {
        let mut core = RendererCore::new(CountingHost::default(), 16.7);
        assert_eq!(core.state(), CoreState::Uninitialized);
        let _ = core.tick();
        assert_eq!(core.state(), CoreState::Running);
        let snap = core.metrics_snapshot();
        assert!(snap.present_count >= 1);
    }

    #[test]
    fn recoverable_fault_transitions_to_recovering() {
        let mut core = RendererCore::new(CountingHost::default(), 16.7);
        core.report_fault(Fault {
            severity: FaultSeverity::Recoverable,
            code: FaultCode::DeviceLost,
            message: "surface lost".into(),
        });
        assert_eq!(core.state(), CoreState::Recovering);
    }

    #[test]
    fn fatal_fault_transitions_to_shutdown() {
        let host = CountingHost::default();
        let mut core = RendererCore::new(host, 16.7);
        core.report_fault(Fault {
            severity: FaultSeverity::Fatal,
            code: FaultCode::HandshakeFailed,
            message: "incompatible".into(),
        });
        assert_eq!(core.state(), CoreState::Shutdown);
    }

    #[test]
    fn shutdown_notifies_host() {
        let mut core = RendererCore::new(CountingHost::default(), 16.7);
        core.shutdown("user_quit");
        assert_eq!(core.state(), CoreState::Shutdown);
    }
}
