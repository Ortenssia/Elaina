//! Host-callback surface.
//!
//! The core is deployment-neutral: it never performs IO, spawns processes, or
//! sends protocol messages directly. Instead it notifies the embedding host
//! through [`HostCallback`]. The process host (`elaina-renderer-app`) implements
//! this to forward protocol events; an embedded test harness implements it to
//! record calls; a future Tauri supervisor implements it to bridge into the
//! runtime event bus.

use crate::fault::Fault;
use elaina_render_protocol::event::{CapabilitySnapshot, Metrics};

/// Callbacks the renderer core invokes on its embedding host.
///
/// Every method has a default no-op so hosts only implement the surfaces they
/// care about. The core calls these from its own thread/task; hosts are
/// responsible for thread-safe forwarding (e.g. channel send) if they need to
/// move the work elsewhere.
pub trait HostCallback: Send + 'static {
    /// The core became ready after startup and capability discovery.
    fn on_ready(&self, _session_id: &str, _renderer_version: &str) {}

    /// The core produced (or refreshed) its capability snapshot. The host
    /// forwards this as a protocol `CapabilitySnapshot` event.
    fn on_capability_snapshot(&self, _snapshot: &CapabilitySnapshot) {}

    /// The core produced a metrics snapshot. The host forwards this as a
    /// protocol `Metrics` event at a low, demand-driven cadence.
    fn on_metrics(&self, _metrics: &Metrics) {}

    /// The core observed a fault. The severity decides whether the host
    /// retries within budget, resyncs via a fresh scene snapshot, or shuts the
    /// renderer down.
    fn on_fault(&self, _fault: &Fault) {}

    /// The core observed a clean shutdown (graceful or forced). The host
    /// forwards this as a protocol `ShutdownComplete` event and tears down the
    /// transport.
    fn on_shutdown(&self, _reason: &str) {}
}

/// A no-op host used as the default when the core is constructed without an
/// explicit callback (e.g. in unit tests that only inspect core state).
#[derive(Debug, Default, Clone, Copy)]
pub struct NullHost;

impl HostCallback for NullHost {}

/// A host that records the most recent callback arguments. Used in tests to
/// assert the core actually notifies the host. Tests that need to observe
/// counts should wrap this in their own `std::sync::Mutex`/atomic counter; the
/// core itself is single-threaded per instance.
#[derive(Debug, Default, Clone)]
pub struct CountingHost;

impl HostCallback for CountingHost {}
