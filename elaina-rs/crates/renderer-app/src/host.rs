//! Process host: drives the [`RendererCore`] from stdin and writes events to
//! stdout via the [`TransportHost`].
//!
//! The host loop:
//! 1. Read the first envelope; it must be a compatible `Handshake`.
//! 2. Construct the [`RendererCore`] with a [`TransportHost`] callback.
//! 3. Emit `Ready` and a `CapabilitySnapshot`.
//! 4. Loop: read the next command, apply it, emit lifecycle events.
//! 5. On `Shutdown`, drain pending events and exit cleanly.
//!
//! This slice implements handshake, heartbeat (metrics on a tick), structured
//! faults, and clean/forced shutdown. Character rendering arrives in later
//! slices; for now commands are accepted and acknowledged at the lifecycle
//! level.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use elaina_render_protocol::envelope::ProtocolVersion;
use elaina_render_protocol::event::{
    CapabilitySnapshot, CharacterLoaded, DragFinished, DragMoved, DragStarted, Event,
    Fault as ProtocolFault, Hit, Metrics, Ready, SceneApplied, SupportState,
};
use elaina_render_protocol::{Command, Envelope};
use elaina_renderer::clock::Clock;
use elaina_renderer::host::HostCallback;
use elaina_renderer::input::InputEvent;
use elaina_renderer::native_window::{
    NativeWindowCommand, NativeWindowError, NativeWindowEventSink,
};
use elaina_renderer::RendererCore;
use tracing::{error, info, warn};

use crate::transport::{validate_handshake, TransportHost, TransportReader, TransportWriter};

struct NativeTransportSink {
    transport: Arc<TransportHost>,
    session_id: String,
    renderer_version: String,
}

impl NativeWindowEventSink for NativeTransportSink {
    fn ready(&self, capabilities: &CapabilitySnapshot) {
        self.transport.emit_event(Event::Ready(Ready {
            session_id: self.session_id.clone(),
            renderer_version: self.renderer_version.clone(),
        }));
        self.transport
            .emit_event(Event::CapabilitySnapshot(capabilities.clone()));
    }

    fn character_loaded(&self, bundle_root: &Path, node_count: u32, texture_count: u32) {
        self.transport
            .emit_event(Event::CharacterLoaded(CharacterLoaded {
                bundle_root: bundle_root.to_string_lossy().to_string(),
                node_count,
                texture_count,
            }));
    }

    fn scene_applied(&self, sequence: u64) {
        self.transport
            .emit_event(Event::SceneApplied(SceneApplied { sequence }));
    }

    fn input(&self, event: &InputEvent) {
        let event = match event {
            InputEvent::Hit { zone, .. } => Event::Hit(Hit { zone: zone.clone() }),
            InputEvent::DragStarted { origin, .. } => Event::DragStarted(DragStarted {
                origin_x: origin.x.round() as i32,
                origin_y: origin.y.round() as i32,
            }),
            InputEvent::DragMoved { delta_x, delta_y } => Event::DragMoved(DragMoved {
                delta_x: *delta_x,
                delta_y: *delta_y,
            }),
            InputEvent::DragFinished { final_point } => Event::DragFinished(DragFinished {
                final_x: final_point.x.round() as i32,
                final_y: final_point.y.round() as i32,
            }),
        };
        self.transport.emit_event(event);
    }

    fn protocol_event(&self, event: Event) {
        self.transport.emit_event(event);
    }

    fn fault(&self, message: &str, recoverable: bool) {
        let fault = ProtocolFault {
            code: "native_window".into(),
            message: message.into(),
            recoverable,
        };
        self.transport.emit_event(if recoverable {
            Event::RecoverableFault(fault)
        } else {
            Event::FatalFault(fault)
        });
    }

    fn shutdown(&self, reason: &str) {
        self.transport.emit_event(Event::ShutdownComplete(
            elaina_render_protocol::event::ShutdownComplete {
                reason: reason.into(),
            },
        ));
    }
}

/// Configuration for the process host.
#[derive(Debug, Clone)]
pub struct HostConfig {
    /// How often (in ticks) to emit a `Metrics` heartbeat.
    pub metrics_every_ticks: u32,
    /// Capability snapshot to emit after handshake. The real platform
    /// capability is determined in Slice 4; this slice reports `unknown`
    /// across the board until then.
    pub capabilities: CapabilitySnapshot,
    /// Renderer version reported in `Ready`.
    pub renderer_version: String,
}

impl Default for HostConfig {
    fn default() -> Self {
        Self {
            metrics_every_ticks: 30,
            capabilities: CapabilitySnapshot {
                gpu_backend: "uninitialized".into(),
                window_mode: "none".into(),
                transparency: SupportState::Unknown,
                always_on_top: SupportState::Unknown,
                click_through: SupportState::Unknown,
                drag: SupportState::Unknown,
                audio_playback: SupportState::Unknown,
                lip_sync: SupportState::Unknown,
                layer_shell: SupportState::Unknown,
            },
            renderer_version: env!("CARGO_PKG_VERSION").into(),
        }
    }
}

/// Run the process host against the given stdin/stdout. Returns the process
/// exit code.
pub fn run(stdin: Box<dyn Read + Send>, stdout: Box<dyn Write + Send>, config: HostConfig) -> i32 {
    let writer = Arc::new(TransportWriter::new(stdout));
    let mut reader = TransportReader::new(stdin);

    // 1. Handshake.
    let handshake = match reader.read_envelope() {
        Ok(Some(env)) => env,
        Ok(None) => {
            error!("stdin closed before handshake");
            return 13;
        }
        Err(e) => {
            error!(error = %e, "handshake read failed");
            return 14;
        }
    };
    let session_id = match validate_handshake(&handshake) {
        Ok(id) => id,
        Err(reason) => {
            error!(%reason, "handshake rejected");
            // Attempt to report a fatal fault if we can still write.
            let host = TransportHost::new(writer.clone(), "rejected".into());
            let host_cb: &dyn HostCallback = &host;
            host_cb.on_fault(&elaina_renderer::fault::Fault::fatal(
                elaina_renderer::fault::FaultCode::HandshakeFailed,
                reason,
            ));
            return 15;
        }
    };
    info!(%session_id, "handshake accepted");

    // 2. Construct core with the transport host.
    let host = TransportHost::new(writer.clone(), session_id.clone());
    let mut core = RendererCore::new(host, 16.7);

    // 3. Emit Ready + CapabilitySnapshot via the host callback.
    {
        let h: &dyn HostCallback = core.host();
        h.on_ready(&session_id, &config.renderer_version);
        h.on_capability_snapshot(&config.capabilities);
    }

    // 4. Command loop.
    let tick_clock = Clock::start();
    let mut tick_count: u32 = 0;
    let mut exit_code = 0;
    loop {
        // Heartbeat: emit metrics on the configured cadence.
        tick_count = tick_count.wrapping_add(1);
        let frame_ms = core.tick();
        if tick_count % config.metrics_every_ticks == 0 {
            let snap = core.metrics_snapshot();
            core.host().on_metrics(&snap);
        }
        let _ = tick_clock.now();
        let _ = frame_ms;

        // Non-blocking: try to read with a tiny budget. In a real process the
        // transport blocks on stdin; we approximate by attempting a read each
        // iteration. For the diagnostic CLI we instead drive purely from
        // stdin so the loop terminates when the host closes the pipe.
        match reader.read_envelope() {
            Ok(Some(env)) => {
                if let Err(code) = handle_command(&mut core, &env, &session_id) {
                    exit_code = code;
                    break;
                }
            }
            Ok(None) => {
                // stdin closed: clean shutdown.
                info!("stdin closed, shutting down");
                core.shutdown("stdin_closed");
                break;
            }
            Err(e) => {
                warn!(error = %e, "transport read error; continuing");
                // A transient framing error should not kill the renderer; the
                // supervisor restarts on repeated faults.
                core.report_fault(elaina_renderer::fault::Fault::recoverable(
                    elaina_renderer::fault::FaultCode::Other,
                    format!("transport read: {e}"),
                ));
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    exit_code
}

/// Run the real native window and versioned stdio transport as one supervised
/// renderer host.
pub fn run_native_supervised(
    stdin: Box<dyn Read + Send>,
    stdout: Box<dyn Write + Send>,
    cache_dir: PathBuf,
    font_path: PathBuf,
    config: HostConfig,
) -> i32 {
    let writer = Arc::new(TransportWriter::new(stdout));
    let mut reader = TransportReader::new(stdin);
    let handshake = match reader.read_envelope() {
        Ok(Some(envelope)) => envelope,
        Ok(None) => {
            error!("stdin closed before native handshake");
            return 13;
        }
        Err(error) => {
            error!(%error, "native handshake read failed");
            return 14;
        }
    };
    let session_id = match validate_handshake(&handshake) {
        Ok(session_id) => session_id,
        Err(reason) => {
            error!(%reason, "native handshake rejected");
            return 15;
        }
    };
    let transport = Arc::new(TransportHost::new(writer, session_id.clone()));
    let sink: Arc<dyn NativeWindowEventSink> = Arc::new(NativeTransportSink {
        transport: transport.clone(),
        session_id,
        renderer_version: config.renderer_version,
    });
    let (command_tx, command_rx) = mpsc::channel();
    std::thread::spawn(move || loop {
        match reader.read_envelope() {
            Ok(Some(envelope)) => match decode_command(&envelope) {
                Ok(command) => {
                    if let Some(native_command) = native_command(envelope.sequence, command) {
                        if command_tx.send(native_command).is_err() {
                            break;
                        }
                    }
                }
                Err(reason) => {
                    transport.emit_event(Event::RecoverableFault(ProtocolFault {
                        code: "command_decode".into(),
                        message: reason,
                        recoverable: true,
                    }));
                }
            },
            Ok(None) => {
                let _ = command_tx.send(NativeWindowCommand::Shutdown("stdin_closed".into()));
                break;
            }
            Err(error) => {
                transport.emit_event(Event::RecoverableFault(ProtocolFault {
                    code: "transport_read".into(),
                    message: error.to_string(),
                    recoverable: true,
                }));
                let _ = command_tx.send(NativeWindowCommand::Shutdown(
                    "transport_read_failed".into(),
                ));
                break;
            }
        }
    });

    match elaina_renderer::native_window::run_supervised(&cache_dir, font_path, command_rx, sink) {
        Ok(()) => 0,
        Err(error) => {
            error!(%error, "native renderer window failed");
            native_window_exit_code(&error)
        }
    }
}

/// Apply one command envelope to the core. Returns `Err(exit_code)` if the
/// process should exit.
fn handle_command<H: HostCallback>(
    core: &mut RendererCore<H>,
    env: &Envelope,
    session_id: &str,
) -> Result<(), i32> {
    // Tolerant: parse the payload as a Command; unknown kinds are reported as
    // recoverable faults rather than crashing.
    let command: Command = match decode_command(env) {
        Ok(c) => c,
        Err(e) => {
            warn!(kind = %env.kind, error = %e, "could not decode command");
            core.report_fault(elaina_renderer::fault::Fault::recoverable(
                elaina_renderer::fault::FaultCode::Other,
                format!("decode {}: {e}", env.kind),
            ));
            return Ok(());
        }
    };
    match command {
        Command::Shutdown(_) => {
            core.shutdown("user_quit");
            return Err(0);
        }
        Command::ApplySceneSnapshot(snapshot) => {
            core.scene_mut().apply_snapshot(&snapshot);
            core.host()
                .on_capability_snapshot(&empty_capability_for_applied());
            // Emit a SceneApplied acknowledgement via a direct event.
            let _ = session_id;
            // The transport host does not expose a direct event sender, so we
            // route the acknowledgement through the metrics callback path as a
            // no-op here; a richer acknowledgement arrives in Slice 8 when the
            // supervisor consumes the full event stream.
            let _ = SceneApplied {
                sequence: env.sequence,
            };
        }
        Command::RequestMetrics(_) => {
            let snap = core.metrics_snapshot();
            core.host().on_metrics(&snap);
        }
        // Other commands are accepted but not yet rendered; they are
        // acknowledged at the lifecycle level only in this slice.
        _ => {
            let metrics = Metrics {
                frame_p50_ms: 0.0,
                frame_p95_ms: 0.0,
                present_count: core.metrics().present_count(),
                idle_visible_cpu_permille: 0,
            };
            core.host().on_metrics(&metrics);
        }
    }
    Ok(())
}

fn command_payload(env: &Envelope) -> serde_json::Value {
    // Reconstruct the internally-tagged shape the Command enum expects.
    serde_json::json!({ "kind": env.kind, "payload": env.payload.clone() })
}

fn decode_command(env: &Envelope) -> Result<Command, String> {
    serde_json::from_value::<Command>(command_payload(env)).map_err(|error| error.to_string())
}

fn native_command(sequence: u64, command: Command) -> Option<NativeWindowCommand> {
    match command {
        Command::ApplySceneSnapshot(snapshot) => Some(NativeWindowCommand::ApplySceneSnapshot {
            envelope_sequence: sequence,
            snapshot,
        }),
        Command::LoadCharacter(command) => Some(NativeWindowCommand::LoadCharacter(command)),
        Command::SetOutfit(command) => Some(NativeWindowCommand::SetOutfit(command)),
        Command::SetMood(command) => Some(NativeWindowCommand::SetMood(command)),
        Command::SetVisibility(command) => {
            Some(NativeWindowCommand::SetVisibility(command.visible))
        }
        Command::SetLayout(command) => Some(NativeWindowCommand::SetLayout(command)),
        Command::SetPresentationLayout(command) => {
            Some(NativeWindowCommand::SetPresentationLayout(command))
        }
        Command::SetGazeTarget(command) => Some(NativeWindowCommand::SetGazeTarget(command)),
        Command::PlayMotion(command) => Some(NativeWindowCommand::PlayMotion(command)),
        Command::BeginSpeech(command) => Some(NativeWindowCommand::BeginSpeech(command)),
        Command::AppendSpeechSegment(command) => {
            Some(NativeWindowCommand::AppendSpeechSegment(command))
        }
        Command::CommitSpeech(command) => Some(NativeWindowCommand::CommitSpeech(command)),
        Command::StopSpeech(command) => Some(NativeWindowCommand::StopSpeech(command)),
        Command::ShowBubble(command) => Some(NativeWindowCommand::ShowBubble(command)),
        Command::HideBubble(_) => Some(NativeWindowCommand::HideBubble),
        Command::SetPlatformMode(command) => {
            Some(NativeWindowCommand::SetPlatformMode(command.mode))
        }
        Command::RequestMetrics(command) => Some(NativeWindowCommand::RequestMetrics(command)),
        Command::Shutdown(command) => Some(NativeWindowCommand::Shutdown(command.reason)),
        Command::Handshake(_) => None,
    }
}

fn native_window_exit_code(error: &NativeWindowError) -> i32 {
    match error {
        NativeWindowError::Bundle(_) | NativeWindowError::Texture { .. } => 21,
        NativeWindowError::EventLoop(_) | NativeWindowError::Gpu(_) => 22,
    }
}

fn empty_capability_for_applied() -> CapabilitySnapshot {
    CapabilitySnapshot {
        gpu_backend: "uninitialized".into(),
        window_mode: "none".into(),
        transparency: SupportState::Unknown,
        always_on_top: SupportState::Unknown,
        click_through: SupportState::Unknown,
        drag: SupportState::Unknown,
        audio_playback: SupportState::Unknown,
        lip_sync: SupportState::Unknown,
        layer_shell: SupportState::Unknown,
    }
}

/// Re-export for the diagnostic CLI / tests.
pub fn current_protocol_version() -> ProtocolVersion {
    ProtocolVersion::CURRENT
}

/// Re-export the [`Ready`] type for tests.
#[allow(dead_code)]
pub type ReadyEvent = Ready;
