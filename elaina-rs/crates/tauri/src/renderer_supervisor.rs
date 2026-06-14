//! Native renderer supervisor.
//!
//! This module owns the Tauri-side supervision of the native renderer host
//! process: host-binary discovery, target-triple-aware packaging, protocol
//! handshake framing, process health and restart backoff, scene snapshot
//! replay, metrics forwarding, backend selection and legacy fallback, and
//! shutdown coordination.
//!
//! **Slice 2 scope**: this module declares the supervisor surface and the
//! portable host-binary resolver, and is feature-gated behind
//! `native-renderer` so the default build (which keeps `web_canvas` as the
//! production backend) does not include it. Native rendering is therefore
//! disabled by default. Actual process spawning, IPC framing, restart
//! backoff, and legacy fallback are wired in Slice 8 against this surface.
//!
//! See:
//! - `Docs/programs/NATIVE_REALTIME_RENDERER_EXECUTION_PLAN.md` (Slices 2, 8)
//! - `Docs/reference/RENDERER_DEPENDENCY_POLICY.md`

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use elaina_render_protocol::command::{kind as command_kind, Handshake};
use elaina_render_protocol::envelope::ProtocolVersion;
use elaina_render_protocol::event::{kind as event_kind, PresentationLayoutChanged, SceneApplied};
use elaina_render_protocol::framing::{encode_frame, MAX_FRAME_BYTES};
use elaina_render_protocol::snapshot::{
    BubbleLayoutSnapshot, CharacterLayoutSnapshot, PresentationLayoutSnapshot, SceneSnapshot,
    WindowSnapshot,
};
use elaina_render_protocol::{Command as RendererCommand, Envelope};
use tauri::{Emitter, Manager};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use tokio::sync::broadcast;

#[derive(Clone)]
pub struct RendererCommandBus {
    sender: broadcast::Sender<RendererCommand>,
}

#[derive(Clone, Default)]
pub struct RendererSceneState {
    snapshot: Arc<RwLock<Option<SceneSnapshot>>>,
}

impl RendererSceneState {
    pub fn replace(&self, snapshot: SceneSnapshot) {
        if let Ok(mut guard) = self.snapshot.write() {
            *guard = Some(snapshot);
        }
    }

    pub fn snapshot(&self) -> Option<SceneSnapshot> {
        self.snapshot.read().ok().and_then(|guard| guard.clone())
    }

    pub fn update_presentation_layout(&self, layout: PresentationLayoutSnapshot) {
        if let Ok(mut guard) = self.snapshot.write() {
            if let Some(snapshot) = guard.as_mut() {
                snapshot.sequence = snapshot.sequence.saturating_add(1);
                snapshot.window = layout.window.clone();
                snapshot.presentation_layout = Some(layout);
            }
        }
    }

    fn apply_command(&self, command: &RendererCommand) {
        match command {
            RendererCommand::SetLayout(layout) => {
                if let Ok(mut guard) = self.snapshot.write() {
                    if let Some(snapshot) = guard.as_mut() {
                        snapshot.sequence = snapshot.sequence.saturating_add(1);
                        snapshot.window.anchor_x = layout.anchor_x;
                        snapshot.window.anchor_y = layout.anchor_y;
                        snapshot.window.width = layout.width;
                        snapshot.window.height = layout.height;
                        if let Some(presentation) = snapshot.presentation_layout.as_mut() {
                            presentation.window = snapshot.window.clone();
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

pub fn presentation_layout_snapshot(
    layout: &elaina_core::infra::loader::config::CompanionPresentationLayout,
    fallback_window: &WindowSnapshot,
) -> PresentationLayoutSnapshot {
    let mut window = fallback_window.clone();
    if let (Some(anchor_x), Some(anchor_y)) = (layout.window.anchor_x, layout.window.anchor_y) {
        window.anchor_x = anchor_x;
        window.anchor_y = anchor_y;
    }
    window.width = layout.window.width;
    window.height = layout.window.height;

    PresentationLayoutSnapshot {
        schema_id: elaina_render_protocol::snapshot::PRESENTATION_LAYOUT_SCHEMA_ID.into(),
        schema_version: elaina_render_protocol::snapshot::PRESENTATION_LAYOUT_SCHEMA_VERSION,
        revision: layout.revision,
        window,
        character: CharacterLayoutSnapshot {
            offset_x: layout.character.offset_x,
            offset_y: layout.character.offset_y,
            scale_permille: layout.character.scale_permille,
        },
        bubble: BubbleLayoutSnapshot {
            offset_x: layout.bubble.offset_x,
            offset_y: layout.bubble.offset_y,
            max_width: layout.bubble.max_width,
        },
    }
}

fn companion_presentation_layout(
    layout: &PresentationLayoutSnapshot,
) -> elaina_core::infra::loader::config::CompanionPresentationLayout {
    use elaina_core::infra::loader::config::{
        CompanionPresentationLayout, PresentationBubbleLayout, PresentationCharacterLayout,
        PresentationWindowLayout,
    };

    CompanionPresentationLayout {
        revision: layout.revision,
        window: PresentationWindowLayout {
            anchor_x: Some(layout.window.anchor_x),
            anchor_y: Some(layout.window.anchor_y),
            width: layout.window.width,
            height: layout.window.height,
        },
        character: PresentationCharacterLayout {
            offset_x: layout.character.offset_x,
            offset_y: layout.character.offset_y,
            scale_permille: layout.character.scale_permille,
        },
        bubble: PresentationBubbleLayout {
            offset_x: layout.bubble.offset_x,
            offset_y: layout.bubble.offset_y,
            max_width: layout.bubble.max_width,
        },
    }
}

pub fn initial_native_window_snapshot(
    mode: &str,
    work_area: Option<(i32, i32, u32, u32)>,
) -> WindowSnapshot {
    const WIDTH: u32 = 720;
    const HEIGHT: u32 = 720;
    const MARGIN: u32 = 24;

    let (anchor_x, anchor_y) = work_area
        .map(|(x, y, width, height)| {
            (
                bottom_right_anchor(x, width, WIDTH, MARGIN),
                bottom_right_anchor(y, height, HEIGHT, MARGIN),
            )
        })
        .unwrap_or((32, 32));

    WindowSnapshot {
        mode: mode.into(),
        anchor_x,
        anchor_y,
        width: WIDTH,
        height: HEIGHT,
    }
}

fn bottom_right_anchor(origin: i32, extent: u32, window_extent: u32, margin: u32) -> i32 {
    let offset = extent.saturating_sub(window_extent.saturating_add(margin));
    (origin as i64 + offset as i64).clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

impl RendererCommandBus {
    pub fn new() -> Self {
        let (sender, _) = broadcast::channel(256);
        Self { sender }
    }

    pub fn send(&self, command: RendererCommand) {
        let _ = self.sender.send(command);
    }

    fn subscribe(&self) -> broadcast::Receiver<RendererCommand> {
        self.sender.subscribe()
    }
}

pub struct NativeRendererEventBridge {
    display_text: String,
    active_speech: Option<(String, String, String)>,
    speech_sequence: u64,
}

impl NativeRendererEventBridge {
    pub fn new() -> Self {
        Self {
            display_text: String::new(),
            active_speech: None,
            speech_sequence: 0,
        }
    }

    pub fn forward(
        &mut self,
        event: &elaina_core::interface::event_types::AppEvent,
        bus: &RendererCommandBus,
    ) {
        use elaina_core::interface::event_types::{
            AppEvent, DialogueEvent, MultimodalEvent, UiEvent,
        };
        use elaina_render_protocol::command::{
            AppendSpeechSegment, BeginSpeech, CommitSpeech, HideBubble, LoadCharacter, PlayMotion,
            SetMood, SetOutfit, ShowBubble, SpeechControl, SpeechTiming, StopSpeech,
        };

        match event {
            AppEvent::Dialogue(DialogueEvent::ZhToken { text }) => {
                self.display_text.push_str(text);
            }
            AppEvent::Dialogue(DialogueEvent::MoodChanged { mood, .. }) => {
                bus.send(RendererCommand::SetMood(SetMood {
                    mood: mood.clone(),
                    weight_permille: 1000,
                }));
            }
            AppEvent::Dialogue(DialogueEvent::ActionChanged { action })
                if !action.is_empty() && action != "none" =>
            {
                bus.send(RendererCommand::PlayMotion(PlayMotion {
                    motion_group: "dialogue".into(),
                    motion_name: action.clone(),
                }));
            }
            AppEvent::Ui(UiEvent::BubbleShow { text, duration_ms }) => {
                bus.send(RendererCommand::ShowBubble(ShowBubble {
                    text: text.clone(),
                    duration_ms: (*duration_ms).min(u32::MAX as u64) as u32,
                }));
            }
            AppEvent::Ui(UiEvent::BubbleHide) => {
                bus.send(RendererCommand::HideBubble(HideBubble {}));
            }
            AppEvent::Ui(UiEvent::MoodUpdated { mood }) => {
                bus.send(RendererCommand::SetMood(SetMood {
                    mood: mood.clone(),
                    weight_permille: 1000,
                }));
            }
            AppEvent::Ui(
                UiEvent::SkinChanged { path, .. } | UiEvent::SkinCacheRefreshed { path },
            ) => match elaina_core::renderer::resource::load_mascot_layout(path) {
                Ok(layout) => {
                    bus.send(RendererCommand::LoadCharacter(LoadCharacter {
                        bundle_root: layout.cache_dir,
                        bundle_manifest: None,
                    }));
                    bus.send(RendererCommand::SetOutfit(SetOutfit {
                        outfit_id: path.clone(),
                    }));
                }
                Err(error) => {
                    tracing::warn!(%error, %path, "native renderer skin reload was skipped");
                }
            },
            AppEvent::Multimodal(MultimodalEvent::TtsIncrementalStarted {
                speech_id,
                turn_id,
                display_text,
            }) => {
                self.speech_sequence = self.speech_sequence.saturating_add(1);
                let turn_id = turn_id
                    .clone()
                    .unwrap_or_else(|| format!("native-turn-{}", self.speech_sequence));
                let cancellation_id = format!("native-cancel-{speech_id}");
                bus.send(RendererCommand::BeginSpeech(BeginSpeech {
                    control: SpeechControl {
                        turn_id: turn_id.clone(),
                        speech_id: speech_id.clone(),
                        request_id: speech_id.clone(),
                        segment_id: 0,
                        sequence: 0,
                        cancellation_id: cancellation_id.clone(),
                        timing: SpeechTiming::default(),
                    },
                    display_text: display_text.clone(),
                }));
                self.display_text.clear();
                self.active_speech = Some((turn_id, speech_id.clone(), cancellation_id));
            }
            AppEvent::Multimodal(MultimodalEvent::TtsSegmentSynthesized {
                speech_id,
                turn_id,
                segment_id,
                sequence,
                wav_path,
                segment_text,
                duration_ms,
            }) => {
                let Some((active_turn_id, _, cancellation_id)) = self
                    .active_speech
                    .as_ref()
                    .filter(|(_, active_speech_id, _)| active_speech_id == speech_id)
                else {
                    return;
                };
                bus.send(RendererCommand::AppendSpeechSegment(AppendSpeechSegment {
                    control: SpeechControl {
                        turn_id: turn_id.clone().unwrap_or_else(|| active_turn_id.clone()),
                        speech_id: speech_id.clone(),
                        request_id: format!("{speech_id}:{segment_id}"),
                        segment_id: *segment_id,
                        sequence: *sequence,
                        cancellation_id: cancellation_id.clone(),
                        timing: SpeechTiming {
                            duration_ms: *duration_ms,
                            lead_in_ms: 0,
                            crossfade_ms: 0,
                            envelope_hint: (*duration_ms / 100).max(1),
                        },
                    },
                    audio_resource: wav_path.clone(),
                    segment_text: segment_text.clone(),
                }));
            }
            AppEvent::Multimodal(MultimodalEvent::TtsIncrementalCommitted {
                speech_id,
                turn_id,
            }) => {
                let Some((active_turn_id, _, _)) = self
                    .active_speech
                    .as_ref()
                    .filter(|(_, active_speech_id, _)| active_speech_id == speech_id)
                else {
                    return;
                };
                bus.send(RendererCommand::CommitSpeech(CommitSpeech {
                    turn_id: turn_id.clone().unwrap_or_else(|| active_turn_id.clone()),
                    speech_id: speech_id.clone(),
                }));
            }
            AppEvent::Multimodal(MultimodalEvent::TtsSynthesized {
                wav_path, turn_id, ..
            }) => {
                self.speech_sequence = self.speech_sequence.saturating_add(1);
                let turn_id = turn_id
                    .clone()
                    .unwrap_or_else(|| format!("native-turn-{}", self.speech_sequence));
                let speech_id = format!("native-speech-{}", self.speech_sequence);
                let cancellation_id = format!("native-cancel-{}", self.speech_sequence);
                let duration_ms = wav_duration_ms(Path::new(wav_path)).unwrap_or(1000);
                let control = SpeechControl {
                    turn_id: turn_id.clone(),
                    speech_id: speech_id.clone(),
                    request_id: speech_id.clone(),
                    segment_id: 0,
                    sequence: self.speech_sequence,
                    cancellation_id: cancellation_id.clone(),
                    timing: SpeechTiming {
                        duration_ms,
                        lead_in_ms: 0,
                        crossfade_ms: 0,
                        envelope_hint: (duration_ms / 100).max(1),
                    },
                };
                bus.send(RendererCommand::BeginSpeech(BeginSpeech {
                    control: control.clone(),
                    display_text: std::mem::take(&mut self.display_text),
                }));
                bus.send(RendererCommand::AppendSpeechSegment(AppendSpeechSegment {
                    control,
                    audio_resource: wav_path.clone(),
                    segment_text: String::new(),
                }));
                bus.send(RendererCommand::CommitSpeech(CommitSpeech {
                    turn_id: turn_id.clone(),
                    speech_id: speech_id.clone(),
                }));
                self.active_speech = Some((turn_id, speech_id, cancellation_id));
            }
            AppEvent::Multimodal(MultimodalEvent::TtsCancelled { .. }) => {
                if let Some((turn_id, speech_id, cancellation_id)) = self.active_speech.take() {
                    bus.send(RendererCommand::StopSpeech(StopSpeech {
                        turn_id,
                        speech_id,
                        cancellation_id,
                    }));
                }
            }
            AppEvent::Multimodal(MultimodalEvent::TtsError { .. }) => {
                if let Some((turn_id, speech_id, cancellation_id)) = self.active_speech.take() {
                    bus.send(RendererCommand::StopSpeech(StopSpeech {
                        turn_id,
                        speech_id,
                        cancellation_id,
                    }));
                }
            }
            _ => {}
        }
    }
}

fn wav_duration_ms(path: &Path) -> Option<u32> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 44 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut offset = 12usize;
    let mut byte_rate = None;
    let mut data_size = None;
    while offset.checked_add(8)? <= bytes.len() {
        let chunk = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().ok()?) as usize;
        let data_start = offset + 8;
        let data_end = data_start.checked_add(size)?;
        if data_end > bytes.len() {
            break;
        }
        if chunk == b"fmt " && size >= 12 {
            byte_rate = Some(u32::from_le_bytes(
                bytes[data_start + 8..data_start + 12].try_into().ok()?,
            ));
        } else if chunk == b"data" {
            data_size = Some(size as u64);
        }
        offset = data_end + (size % 2);
    }
    let rate = byte_rate?.max(1) as u64;
    Some(((data_size? * 1000) / rate).min(u32::MAX as u64) as u32)
}

/// Selected renderer backend. Mirrors the planned
/// `companion.renderer_backend` setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RendererBackend {
    /// Current WebView + React + Canvas2D path. Production default until the
    /// native acceptance gates close.
    WebCanvas,
    /// Native `wgpu` renderer in a supervised host process.
    NativeWgpu,
}

impl Default for RendererBackend {
    fn default() -> Self {
        // The default MUST remain WebCanvas until Slice 10 closes all native
        // acceptance gates. Never change this default without an explicit
        // product-owner sign-off recorded in the planning record.
        RendererBackend::WebCanvas
    }
}

/// Supervisor configuration. The host binary path is resolved at runtime from
/// the project root; it is never hard-coded.
#[derive(Debug, Clone)]
pub struct SupervisorConfig {
    /// Backend selected for this run.
    pub backend: RendererBackend,
    /// Maximum renderer restart attempts before falling back to legacy.
    pub max_restarts: u32,
    /// Protocol version the supervisor will offer during handshake.
    pub protocol_version: ProtocolVersion,
}

impl Default for SupervisorConfig {
    fn default() -> Self {
        Self {
            backend: RendererBackend::default(),
            max_restarts: 3,
            protocol_version: ProtocolVersion::CURRENT,
        }
    }
}

/// Resolve the native renderer host binary for the current target triple.
///
/// The host binary is packaged alongside the Tauri shell as a target-triple
/// specific artifact. The expected layout is:
///
/// ```text
/// <runtime_root>/renderer/elaina-renderer-<host-triple><exe-suffix>
/// ```
///
/// `<runtime_root>` is supplied by the caller (resolved through the runtime's
/// portable path helpers) and `<host-triple>` is derived from
/// [`host_triple`]. No absolute workspace path is embedded.
pub fn resolve_host_binary(runtime_root: &Path) -> PathBuf {
    let mut path = runtime_root.to_path_buf();
    path.push("renderer");
    let triple = host_triple();
    let exe = std::env::consts::EXE_SUFFIX;
    path.push(format!("elaina-renderer-{triple}{exe}"));
    path
}

/// Resolve the first runnable renderer host candidate.
///
/// Packaged builds use the target-triple-specific `renderer/` artifact.
/// Development builds fall back to the active Cargo profile under the
/// discovered project root.
pub fn resolve_existing_host_binary(runtime_root: &Path) -> Option<PathBuf> {
    host_binary_candidates(runtime_root)
        .into_iter()
        .find(|path| path.is_file())
}

fn host_binary_candidates(runtime_root: &Path) -> Vec<PathBuf> {
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    let executable = format!("elaina-renderer{}", std::env::consts::EXE_SUFFIX);
    vec![
        resolve_host_binary(runtime_root),
        runtime_root
            .join("elaina-rs")
            .join("target")
            .join(profile)
            .join(&executable),
        runtime_root.join("target").join(profile).join(&executable),
    ]
}

/// Return the host target triple this supervisor was built for, derived at
/// runtime from the compiled-in `std::env::consts` rather than from
/// `env!("TARGET")` (which is not reliably available to `env!` under every
/// cargo invocation). Used for target-triple-aware packaging so a Windows
/// supervisor never tries to launch a Linux renderer binary.
pub fn host_triple() -> &'static str {
    // Map the std platform constants onto the canonical Rust target triples
    // the build/packaging pipeline uses. Add rows here when new targets are
    // validated; do not silently fall back to a wrong triple.
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "x86_64-pc-windows-msvc",
        ("windows", "aarch64") => "aarch64-pc-windows-msvc",
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        _ => "unknown-target",
    }
}

/// Supervisor surface. Slice 8 fills in the spawn/restart/forward behavior.
pub struct RendererSupervisor {
    config: SupervisorConfig,
}

impl RendererSupervisor {
    pub fn new(config: SupervisorConfig) -> Self {
        Self { config }
    }

    /// Selected backend.
    pub fn backend(&self) -> RendererBackend {
        self.config.backend
    }

    /// Whether the supervisor is enabled (i.e. native rendering is selected
    /// and the feature is compiled in). The Tauri shell checks this before
    /// attempting to spawn the renderer host.
    pub fn is_enabled(&self) -> bool {
        matches!(self.config.backend, RendererBackend::NativeWgpu)
    }

    /// Return the runtime configuration.
    pub fn config(&self) -> &SupervisorConfig {
        &self.config
    }
}

/// Supervise the real native-window renderer until its restart budget is
/// exhausted or the owning Tauri runtime drops this task.
///
/// `kill_on_drop(true)` guarantees that exiting the shell does not orphan a
/// realtime renderer process. Protocol routing and snapshot replay are added
/// on top of this process lifecycle in the next integration sub-slice.
pub async fn supervise_native_window(
    config: SupervisorConfig,
    runtime_root: PathBuf,
    scene_state: RendererSceneState,
    app_handle: tauri::AppHandle,
    command_bus: RendererCommandBus,
) {
    if !matches!(config.backend, RendererBackend::NativeWgpu) {
        return;
    }

    let Some(host_binary) = resolve_existing_host_binary(&runtime_root) else {
        tracing::error!(
            runtime_root = %runtime_root.display(),
            "native renderer host binary not found"
        );
        return;
    };

    let mut command_rx = command_bus.subscribe();
    let mut restart_count = 0u32;
    loop {
        let Some(snapshot) = scene_state.snapshot() else {
            tracing::error!("native renderer scene snapshot was not initialized");
            return;
        };
        let cache_dir = PathBuf::from(&snapshot.character.bundle_root);
        tracing::info!(
            host = %host_binary.display(),
            cache_dir = %cache_dir.display(),
            restart_count,
            "starting native renderer"
        );
        let child = Command::new(&host_binary)
            .arg("--native-host")
            .arg(&cache_dir)
            .current_dir(&runtime_root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn();

        let mut child = match child {
            Ok(child) => child,
            Err(error) => {
                tracing::error!(%error, "failed to spawn native renderer");
                return;
            }
        };

        let mut child_stdin = match child.stdin.take() {
            Some(stdin) => stdin,
            None => {
                tracing::error!("native renderer stdin unavailable");
                let _ = child.kill().await;
                return;
            }
        };
        let mut child_stdout = match child.stdout.take() {
            Some(stdout) => stdout,
            None => {
                tracing::error!("native renderer stdout unavailable");
                let _ = child.kill().await;
                return;
            }
        };
        let session_id = format!("renderer-{}-{restart_count}", std::process::id());
        let handshake = Envelope {
            protocol_version: config.protocol_version,
            session_id: session_id.clone(),
            message_id: format!("handshake-{restart_count}"),
            sequence: 1,
            timestamp: now_ms(),
            kind: command_kind::HANDSHAKE.into(),
            payload: serde_json::to_value(Handshake {
                session_id: session_id.clone(),
                protocol_version: config.protocol_version,
                host_name: "elaina-tauri".into(),
                host_version: env!("CARGO_PKG_VERSION").into(),
            })
            .expect("handshake serializes"),
        };
        if let Err(error) = write_envelope(&mut child_stdin, &handshake).await {
            tracing::warn!(%error, "failed to send renderer handshake");
            let _ = child.kill().await;
            let _ = child.wait().await;
            if !schedule_restart(&config, &mut restart_count, None).await {
                break;
            }
            continue;
        }
        if let Err(error) = wait_for_event(&mut child_stdout, event_kind::READY, &app_handle).await
        {
            tracing::warn!(%error, "renderer did not become ready");
            let _ = child.kill().await;
            let status = child.wait().await.ok();
            if !schedule_restart(&config, &mut restart_count, status).await {
                break;
            }
            continue;
        }

        let snapshot_envelope = Envelope {
            protocol_version: config.protocol_version,
            session_id,
            message_id: format!("scene-snapshot-{restart_count}"),
            sequence: 2,
            timestamp: now_ms(),
            kind: command_kind::APPLY_SCENE_SNAPSHOT.into(),
            payload: serde_json::to_value(&snapshot).expect("scene snapshot serializes"),
        };
        if let Err(error) = write_envelope(&mut child_stdin, &snapshot_envelope).await {
            tracing::warn!(%error, "failed to send renderer scene snapshot");
            let _ = child.kill().await;
            let status = child.wait().await.ok();
            if !schedule_restart(&config, &mut restart_count, status).await {
                break;
            }
            continue;
        }
        match wait_for_event(&mut child_stdout, event_kind::SCENE_APPLIED, &app_handle).await {
            Ok(envelope) => {
                let acknowledged = serde_json::from_value::<SceneApplied>(envelope.payload)
                    .map_err(|error| error.to_string())
                    .and_then(|event| {
                        if event.sequence == snapshot_envelope.sequence {
                            Ok(())
                        } else {
                            Err(format!(
                                "renderer acknowledged scene sequence {}, expected {}",
                                event.sequence, snapshot_envelope.sequence
                            ))
                        }
                    });
                if let Err(error) = acknowledged {
                    tracing::warn!(%error, "renderer acknowledged the wrong scene snapshot");
                    let _ = child.kill().await;
                    let status = child.wait().await.ok();
                    if !schedule_restart(&config, &mut restart_count, status).await {
                        break;
                    }
                    continue;
                }
            }
            Err(error) => {
                tracing::warn!(%error, "renderer did not acknowledge scene snapshot");
                let _ = child.kill().await;
                let status = child.wait().await.ok();
                if !schedule_restart(&config, &mut restart_count, status).await {
                    break;
                }
                continue;
            }
        }
        tracing::info!(
            restart_count,
            snapshot_sequence = snapshot.sequence,
            "native renderer ready and durable scene snapshot applied"
        );
        let event_drain = tokio::spawn(drain_renderer_events(child_stdout, app_handle.clone()));
        let mut runtime_sequence = 3u64;
        let status = loop {
            tokio::select! {
                status = child.wait() => {
                    match status {
                        Ok(status) => break status,
                        Err(error) => {
                            tracing::warn!(%error, "native renderer wait failed");
                            if let Err(kill_error) = child.kill().await {
                                tracing::warn!(%kill_error, "failed to kill renderer after wait error");
                            }
                            event_drain.abort();
                            return;
                        }
                    }
                }
                command = command_rx.recv() => {
                    let command = match command {
                        Ok(command) => command,
                        Err(broadcast::error::RecvError::Lagged(skipped)) => {
                            tracing::warn!(skipped, "native renderer command bus lagged");
                            continue;
                        }
                        Err(broadcast::error::RecvError::Closed) => {
                            tracing::warn!("native renderer command bus closed");
                            let _ = child.kill().await;
                            match child.wait().await {
                                Ok(status) => break status,
                                Err(error) => {
                                    tracing::warn!(%error, "renderer wait failed after command bus closed");
                                    event_drain.abort();
                                    return;
                                }
                            }
                        }
                    };
                    scene_state.apply_command(&command);
                    let envelope = renderer_command_envelope(
                        command,
                        config.protocol_version,
                        &snapshot.session_id,
                        restart_count,
                        runtime_sequence,
                    );
                    runtime_sequence = runtime_sequence.saturating_add(1);
                    if let Err(error) = write_envelope(&mut child_stdin, &envelope).await {
                        tracing::warn!(%error, "native renderer command write failed");
                        let _ = child.kill().await;
                        match child.wait().await {
                            Ok(status) => break status,
                            Err(error) => {
                                tracing::warn!(%error, "renderer wait failed after command write");
                                event_drain.abort();
                                return;
                            }
                        }
                    }
                }
            }
        };
        event_drain.abort();

        if !schedule_restart(&config, &mut restart_count, Some(status)).await {
            break;
        }
    }
}

fn renderer_command_envelope(
    command: RendererCommand,
    protocol_version: ProtocolVersion,
    session_id: &str,
    restart_count: u32,
    sequence: u64,
) -> Envelope {
    let serialized = serde_json::to_value(command).expect("renderer command serializes");
    let kind = serialized
        .get("kind")
        .and_then(serde_json::Value::as_str)
        .expect("renderer command kind");
    Envelope {
        protocol_version,
        session_id: session_id.to_string(),
        message_id: format!("runtime-{restart_count}-{sequence}"),
        sequence,
        timestamp: now_ms(),
        kind: kind.to_string(),
        payload: serialized
            .get("payload")
            .cloned()
            .unwrap_or(serde_json::Value::Null),
    }
}

async fn schedule_restart(
    config: &SupervisorConfig,
    restart_count: &mut u32,
    status: Option<std::process::ExitStatus>,
) -> bool {
    if *restart_count >= config.max_restarts {
        tracing::error!(
            ?status,
            restart_count = *restart_count,
            "native renderer restart budget exhausted; legacy fallback remains available"
        );
        return false;
    }
    *restart_count += 1;
    let delay_ms = 250u64.saturating_mul(1u64 << (*restart_count).min(4));
    tracing::warn!(
        ?status,
        restart_count = *restart_count,
        delay_ms,
        "native renderer exited; restarting within budget"
    );
    tokio::time::sleep(Duration::from_millis(delay_ms)).await;
    true
}

async fn write_envelope<W: tokio::io::AsyncWrite + Unpin>(
    writer: &mut W,
    envelope: &Envelope,
) -> std::io::Result<()> {
    let frame = encode_frame(envelope)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error.to_string()))?;
    writer.write_all(&frame).await?;
    writer.flush().await
}

async fn wait_for_event<R: AsyncRead + Unpin>(
    reader: &mut R,
    expected_kind: &str,
    app_handle: &tauri::AppHandle,
) -> Result<Envelope, String> {
    tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            let envelope = read_envelope(reader)
                .await
                .map_err(|error| error.to_string())?;
            tracing::info!(
                kind = %envelope.kind,
                sequence = envelope.sequence,
                "native renderer event"
            );
            forward_renderer_event(app_handle, &envelope);
            if envelope.kind == expected_kind {
                return Ok(envelope);
            }
            if envelope.kind == event_kind::FATAL_FAULT {
                return Err(format!("renderer fatal fault: {}", envelope.payload));
            }
        }
    })
    .await
    .map_err(|_| format!("timed out waiting for {expected_kind}"))?
}

async fn drain_renderer_events<R: AsyncRead + Unpin>(mut reader: R, app_handle: tauri::AppHandle) {
    loop {
        match read_envelope(&mut reader).await {
            Ok(envelope) => {
                tracing::info!(
                    kind = %envelope.kind,
                    sequence = envelope.sequence,
                    "native renderer event"
                );
                forward_renderer_event(&app_handle, &envelope);
            }
            Err(error) => {
                tracing::debug!(%error, "renderer event stream ended");
                break;
            }
        }
    }
}

fn forward_renderer_event(app_handle: &tauri::AppHandle, envelope: &Envelope) {
    if envelope.kind == event_kind::HIT || envelope.kind == event_kind::DRAG_STARTED {
        let runtime = app_handle
            .state::<crate::ManagedAppState>()
            .lock()
            .ok()
            .and_then(|mut state| {
                state.last_user_activity_at = std::time::Instant::now();
                state
                    .app_context
                    .as_ref()
                    .map(|context| context.runtime.clone())
            });
        if let Some(runtime) = runtime {
            runtime.record_life_interaction();
        }
    }
    if envelope.kind == event_kind::PRESENTATION_LAYOUT_CHANGED {
        match envelope.payload_as::<PresentationLayoutChanged>() {
            Ok(change) if change.committed => {
                let app_handle = app_handle.clone();
                tauri::async_runtime::spawn(async move {
                    let runtime = app_handle
                        .state::<crate::ManagedAppState>()
                        .lock()
                        .ok()
                        .and_then(|state| {
                            state
                                .app_context
                                .as_ref()
                                .map(|context| context.runtime.clone())
                        });
                    let Some(runtime) = runtime else {
                        tracing::warn!(
                            interaction_id = %change.interaction_id,
                            "native layout commit arrived before runtime initialization"
                        );
                        return;
                    };
                    let proposed = companion_presentation_layout(&change.layout);
                    if let Err(error) = runtime
                        .commit_presentation_layout(change.base_revision, proposed)
                        .await
                    {
                        tracing::warn!(
                            %error,
                            interaction_id = %change.interaction_id,
                            "native presentation layout commit rejected"
                        );
                    }
                    if let Err(error) = crate::commands::protocol::sync_app_context_config(
                        &app_handle.state::<crate::ManagedAppState>(),
                    ) {
                        tracing::warn!(
                            %error,
                            interaction_id = %change.interaction_id,
                            "failed to synchronize native presentation layout"
                        );
                    }
                });
            }
            Ok(_) => {}
            Err(error) => {
                tracing::warn!(%error, "invalid native presentation layout event");
            }
        }
    }
    if let Err(error) = app_handle.emit("native-renderer-event", envelope) {
        tracing::warn!(%error, kind = %envelope.kind, "failed to forward native renderer event");
    }
}

async fn read_envelope<R: AsyncRead + Unpin>(reader: &mut R) -> std::io::Result<Envelope> {
    let mut prefix = [0u8; 4];
    reader.read_exact(&mut prefix).await?;
    let len = u32::from_le_bytes(prefix) as usize;
    if len as u64 > MAX_FRAME_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "renderer frame exceeds protocol maximum",
        ));
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body).await?;
    serde_json::from_slice(&body)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error.to_string()))
}

fn now_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_backend_is_web_canvas() {
        assert_eq!(RendererBackend::default(), RendererBackend::WebCanvas);
    }

    #[test]
    fn legacy_supervisor_is_disabled() {
        let sup = RendererSupervisor::new(SupervisorConfig::default());
        assert!(!sup.is_enabled());
    }

    #[test]
    fn native_supervisor_is_enabled() {
        let sup = RendererSupervisor::new(SupervisorConfig {
            backend: RendererBackend::NativeWgpu,
            ..SupervisorConfig::default()
        });
        assert!(sup.is_enabled());
    }

    #[test]
    fn host_binary_path_is_target_specific_and_relative() {
        let root = Path::new("/runtime");
        let bin = resolve_host_binary(root);
        let s = bin.to_string_lossy().to_string();
        // The path is built from the runtime root + renderer dir + target
        // triple, never a hard-coded workspace path.
        assert!(s.contains("renderer"));
        assert!(s.contains(host_triple()));
        // The binary name is target-specific.
        assert!(s.contains("elaina-renderer-"));
    }

    #[test]
    fn host_binary_candidates_include_packaged_and_development_paths() {
        let candidates = host_binary_candidates(Path::new("/runtime"));
        assert_eq!(candidates.len(), 3);
        assert!(candidates[0].to_string_lossy().contains("elaina-renderer-"));
        assert!(candidates[1].to_string_lossy().contains("target"));
        assert!(candidates[2].to_string_lossy().contains("target"));
    }

    #[test]
    fn initial_native_window_anchors_to_work_area_bottom_right() {
        let snapshot = initial_native_window_snapshot("overlay", Some((0, 0, 1920, 1080)));
        assert_eq!(snapshot.mode, "overlay");
        assert_eq!(snapshot.anchor_x, 1176);
        assert_eq!(snapshot.anchor_y, 336);
        assert_eq!(snapshot.width, 720);
        assert_eq!(snapshot.height, 720);
    }

    #[test]
    fn initial_native_window_handles_small_and_negative_monitor_work_areas() {
        let snapshot = initial_native_window_snapshot("overlay", Some((-1280, 0, 640, 600)));
        assert_eq!(snapshot.anchor_x, -1280);
        assert_eq!(snapshot.anchor_y, 0);
    }

    #[test]
    fn presentation_layout_uses_fallback_anchor_until_committed() {
        let fallback = initial_native_window_snapshot("overlay", Some((0, 0, 1920, 1080)));
        let mut layout = elaina_core::infra::loader::config::CompanionPresentationLayout::default();
        layout.character.offset_x = 45;
        let snapshot = presentation_layout_snapshot(&layout, &fallback);

        assert_eq!(snapshot.window.anchor_x, fallback.anchor_x);
        assert_eq!(snapshot.window.anchor_y, fallback.anchor_y);
        assert_eq!(snapshot.character.offset_x, 45);
    }

    #[test]
    fn presentation_layout_round_trips_to_core_commit_shape() {
        let mut snapshot = PresentationLayoutSnapshot::default();
        snapshot.revision = 4;
        snapshot.window.anchor_x = 120;
        snapshot.window.anchor_y = 80;
        snapshot.window.width = 840;
        snapshot.window.height = 920;
        snapshot.character.offset_x = -24;
        snapshot.character.scale_permille = 1250;
        snapshot.bubble.offset_y = 32;
        snapshot.bubble.max_width = 480;

        let layout = companion_presentation_layout(&snapshot);
        assert_eq!(layout.revision, 4);
        assert_eq!(layout.window.anchor_x, Some(120));
        assert_eq!(layout.window.anchor_y, Some(80));
        assert_eq!(layout.window.width, 840);
        assert_eq!(layout.character.offset_x, -24);
        assert_eq!(layout.character.scale_permille, 1250);
        assert_eq!(layout.bubble.offset_y, 32);
        assert_eq!(layout.bubble.max_width, 480);
    }

    #[test]
    fn renderer_scene_state_updates_recovery_layout() {
        let state = RendererSceneState::default();
        state.replace(SceneSnapshot {
            window: initial_native_window_snapshot("overlay", None),
            ..SceneSnapshot::default()
        });
        let mut layout = PresentationLayoutSnapshot::default();
        layout.revision = 2;
        layout.window = WindowSnapshot {
            mode: "overlay".into(),
            anchor_x: 100,
            anchor_y: 200,
            width: 800,
            height: 900,
        };

        state.update_presentation_layout(layout.clone());
        let recovery = state.snapshot().expect("recovery snapshot");
        assert_eq!(recovery.presentation_layout, Some(layout));
        assert_eq!(recovery.window.anchor_x, 100);
        assert_eq!(recovery.sequence, 1);
    }

    #[test]
    fn incremental_bridge_emits_begin_segment_and_commit_commands() {
        use elaina_core::interface::event_types::{AppEvent, MultimodalEvent};

        let bus = RendererCommandBus::new();
        let mut receiver = bus.subscribe();
        let mut bridge = NativeRendererEventBridge::new();
        bridge.forward(
            &AppEvent::Multimodal(MultimodalEvent::TtsIncrementalStarted {
                speech_id: "speech-1".into(),
                turn_id: Some("turn-1".into()),
                display_text: "Hello. World.".into(),
            }),
            &bus,
        );
        bridge.forward(
            &AppEvent::Multimodal(MultimodalEvent::TtsSegmentSynthesized {
                speech_id: "speech-1".into(),
                turn_id: Some("turn-1".into()),
                segment_id: 0,
                sequence: 0,
                wav_path: "Voice/Data/Process/tts_cache/segment.wav".into(),
                segment_text: "Hello.".into(),
                duration_ms: 500,
            }),
            &bus,
        );
        bridge.forward(
            &AppEvent::Multimodal(MultimodalEvent::TtsIncrementalCommitted {
                speech_id: "speech-1".into(),
                turn_id: Some("turn-1".into()),
            }),
            &bus,
        );

        assert!(matches!(
            receiver.try_recv().unwrap(),
            RendererCommand::BeginSpeech(_)
        ));
        assert!(matches!(
            receiver.try_recv().unwrap(),
            RendererCommand::AppendSpeechSegment(_)
        ));
        assert!(matches!(
            receiver.try_recv().unwrap(),
            RendererCommand::CommitSpeech(_)
        ));
    }

    #[test]
    fn runtime_command_envelope_preserves_kind_and_sequence() {
        let envelope = renderer_command_envelope(
            RendererCommand::HideBubble(elaina_render_protocol::command::HideBubble {}),
            ProtocolVersion::CURRENT,
            "session-1",
            2,
            17,
        );
        assert_eq!(envelope.kind, command_kind::HIDE_BUBBLE);
        assert_eq!(envelope.sequence, 17);
        assert_eq!(envelope.message_id, "runtime-2-17");
    }
}
