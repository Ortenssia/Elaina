//! Tauri bridge managing the embedded native D3D11 + DirectComposition character stage
//! behind the transparent React UI overlay (`Route 2`).
//!
//! Reports explicit `supported` / `degraded` / `unsupported` capability status and
//! gracefully degrades to WebView2 Canvas 2D on non-Windows platforms or when
//! `ELAINA_DISABLE_NATIVE_STAGE=1` is set.

use serde::{Deserialize, Serialize};
use tauri::Manager;
#[cfg(target_os = "windows")]
use std::path::PathBuf;
#[cfg(target_os = "windows")]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(target_os = "windows")]
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Deserialize)]
pub struct NativeMascotStageSyncPayload {
    pub visible: bool,
    pub css_left: f32,
    pub css_top: f32,
    pub css_width: f32,
    pub css_height: f32,
    pub css_pixel_ratio: f32,
    #[serde(default)]
    pub viewport_css_width: Option<f32>,
    pub layout_path: Option<String>,
    pub mood: Option<String>,
    pub motion_group: Option<String>,
    pub ambient_posture: Option<String>,
    pub speech_text: Option<String>,
    pub mouth_open: Option<f32>,
    #[serde(default)]
    pub mouth_form: Option<f32>,
    #[serde(default)]
    pub audio_active: Option<bool>,
    #[serde(default)]
    pub audio_wav_path: Option<String>,
    #[serde(default)]
    pub audio_playback_nonce: Option<u64>,
    #[serde(default)]
    pub client_known_revision: u64,
    #[serde(default)]
    pub mount_epoch: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NativeMascotStageSyncReply {
    pub status: String,
    pub adapter_name: String,
    pub outfit_revision: u64,
    pub mask_aspect: f32,
    pub hit_rects: Option<Vec<[f32; 4]>>,
    pub hit_part_rects: Option<Vec<[f32; 5]>>,
    pub error: Option<String>,
    pub presented_frames: u64,
    pub native_visible: bool,
    pub host_topmost_allowed: bool,
}

pub struct NativeStageBridge {
    #[cfg(target_os = "windows")]
    stage: Mutex<Option<Arc<elaina_companion_stage::embedded::EmbeddedNativeStage>>>,
    #[cfg(target_os = "windows")]
    host_topmost_allowed: AtomicBool,
}

impl NativeStageBridge {
    pub fn new() -> Self {
        Self {
            #[cfg(target_os = "windows")]
            stage: Mutex::new(None),
            #[cfg(target_os = "windows")]
            host_topmost_allowed: AtomicBool::new(true),
        }
    }

    pub fn hide(&self) {
        self.hide_with_epoch(None);
    }

    pub fn hide_with_epoch(&self, mount_epoch: Option<u64>) {
        #[cfg(target_os = "windows")]
        let stage = self.stage.lock().ok().and_then(|g| g.clone());
        #[cfg(target_os = "windows")]
        if let Some(stage) = stage {
            stage.hide_with_epoch(mount_epoch);
        }
        #[cfg(not(target_os = "windows"))]
        let _ = mount_epoch;
    }

    pub fn set_modal_suppressed(&self, suppressed: bool) {
        #[cfg(target_os = "windows")]
        let stage = self.stage.lock().ok().and_then(|g| g.clone());
        #[cfg(target_os = "windows")]
        if let Some(stage) = stage {
            stage.set_modal_suppressed(suppressed);
        }
        #[cfg(not(target_os = "windows"))]
        let _ = suppressed;
    }

    pub fn set_host_topmost_allowed(&self, allowed: bool) {
        #[cfg(target_os = "windows")]
        {
            self.host_topmost_allowed.store(allowed, Ordering::SeqCst);
            let stage = self.stage.lock().ok().and_then(|g| g.clone());
            if let Some(stage) = stage {
                stage.set_host_topmost_allowed(allowed);
            }
        }
        #[cfg(not(target_os = "windows"))]
        let _ = allowed;
    }

    pub fn is_host_topmost_allowed(&self) -> bool {
        #[cfg(target_os = "windows")]
        {
            self.host_topmost_allowed.load(Ordering::Acquire)
        }
        #[cfg(not(target_os = "windows"))]
        {
            false
        }
    }

    pub fn wake(&self) {
        #[cfg(target_os = "windows")]
        let stage = self.stage.lock().ok().and_then(|g| g.clone());
        #[cfg(target_os = "windows")]
        if let Some(stage) = stage {
            stage.wake();
        }
    }

    pub fn hit_test_screen_point(&self, screen_x: i32, screen_y: i32) -> bool {
        #[cfg(target_os = "windows")]
        {
            let stage = self.stage.lock().ok().and_then(|g| g.clone());
            if let Some(stage) = stage {
                return stage.hit_test_screen_point(screen_x, screen_y);
            }
            false
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (screen_x, screen_y);
            false
        }
    }

    pub fn shutdown(&self) {
        #[cfg(target_os = "windows")]
        let stage = self.stage.lock().ok().and_then(|mut g| g.take());
        #[cfg(target_os = "windows")]
        if let Some(stage) = stage {
            stage.shutdown();
        }
    }
}

fn native_stage_disabled_by_env() -> bool {
    std::env::var("ELAINA_DISABLE_NATIVE_STAGE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

#[tauri::command]
pub async fn native_mascot_stage_sync(
    window: tauri::WebviewWindow,
    bridge: tauri::State<'_, NativeStageBridge>,
    payload: NativeMascotStageSyncPayload,
) -> Result<NativeMascotStageSyncReply, String> {
    if native_stage_disabled_by_env() {
        return Ok(NativeMascotStageSyncReply {
            status: "unsupported".into(),
            adapter_name: String::new(),
            outfit_revision: 0,
            mask_aspect: 0.66,
            hit_rects: None,
            hit_part_rects: None,
            error: Some("Disabled by ELAINA_DISABLE_NATIVE_STAGE".into()),
            presented_frames: 0,
            native_visible: false,
            host_topmost_allowed: false,
        });
    }

    let low_memory_sleeping = window
        .app_handle()
        .try_state::<crate::ManagedAppState>()
        .and_then(|state| state.lock().ok().map(|s| s.low_memory_sleeping))
        .unwrap_or(false);
    if low_memory_sleeping {
        return Ok(NativeMascotStageSyncReply {
            status: "supported".into(),
            adapter_name: String::new(),
            outfit_revision: payload.client_known_revision,
            mask_aspect: 0.66,
            hit_rects: None,
            hit_part_rects: None,
            error: None,
            presented_frames: 0,
            native_visible: false,
            host_topmost_allowed: false,
        });
    }

    #[cfg(target_os = "windows")]
    {
        let owner_hwnd = match window.hwnd() {
            Ok(hwnd) => hwnd.0 as isize,
            Err(err) => {
                return Ok(NativeMascotStageSyncReply {
                    status: "degraded".into(),
                    adapter_name: String::new(),
                    outfit_revision: 0,
                    mask_aspect: 0.66,
                    hit_rects: None,
                    hit_part_rects: None,
                    error: Some(format!("Unable to resolve owner HWND: {err}")),
                    presented_frames: 0,
                    native_visible: false,
                    host_topmost_allowed: bridge.is_host_topmost_allowed(),
                });
            }
        };

        // Snapshot `ManagedAppState` BEFORE acquiring `bridge.stage.lock()` so we never
        // invert lock ordering (`bridge.stage -> ManagedAppState`) and never re-enter
        // `ManagedAppState` via `WindowManager::is_host_topmost_allowed()`.
        let (sleeping_now, wm_snapshot, configured_always_on_top) = window
            .app_handle()
            .try_state::<crate::ManagedAppState>()
            .and_then(|state| {
                state.lock().ok().map(|s| {
                    let configured = s
                        .app_context
                        .as_ref()
                        .map(|ctx| ctx.runtime.current_runtime_config().companion.always_on_top)
                        .unwrap_or(true);
                    (s.low_memory_sleeping, s.window_manager.clone(), configured)
                })
            })
            .unwrap_or((false, None, true));
        if sleeping_now {
            return Ok(NativeMascotStageSyncReply {
                status: "supported".into(),
                adapter_name: String::new(),
                outfit_revision: payload.client_known_revision,
                mask_aspect: 0.66,
                hit_rects: None,
                hit_part_rects: None,
                error: None,
                presented_frames: 0,
                native_visible: false,
                host_topmost_allowed: false,
            });
        }

        let stage = {
            let mut guard = match bridge.stage.lock() {
                Ok(g) => g,
                Err(_) => {
                    return Ok(NativeMascotStageSyncReply {
                        status: "degraded".into(),
                        adapter_name: String::new(),
                        outfit_revision: 0,
                        mask_aspect: 0.66,
                        hit_rects: None,
                        hit_part_rects: None,
                        error: Some("Native stage mutex poisoned".into()),
                        presented_frames: 0,
                        native_visible: false,
                        host_topmost_allowed: bridge.is_host_topmost_allowed(),
                    });
                }
            };
            if guard.is_none() {
                // Read modal suppression & host topmost authority directly from `WindowManager`'s
                // inner flags under `bridge.stage` lock (strictly without touching `ManagedAppState`)
                // so `WindowManager` transitions cannot race or self-deadlock during stage startup.
                let initial_suppressed = wm_snapshot
                    .as_ref()
                    .is_some_and(|wm| wm.is_native_stage_modal_suppressed());
                let wm_topmost_allowed = wm_snapshot
                    .as_ref()
                    .map(|wm| wm.is_host_topmost_allowed_with_config(configured_always_on_top))
                    .unwrap_or(configured_always_on_top);
                tracing::info!("Starting embedded native D3D11 companion character stage");
                let started = Arc::new(
                    elaina_companion_stage::embedded::EmbeddedNativeStage::start(),
                );
                let initial_topmost_allowed =
                    bridge.is_host_topmost_allowed() && wm_topmost_allowed;
                started.set_host_topmost_allowed(initial_topmost_allowed);
                if initial_suppressed {
                    started.set_modal_suppressed(true);
                }
                *guard = Some(started);
            }
            match guard.clone() {
                Some(s) => s,
                None => {
                    return Ok(NativeMascotStageSyncReply {
                        status: "degraded".into(),
                        adapter_name: String::new(),
                        outfit_revision: 0,
                        mask_aspect: 0.66,
                        hit_rects: None,
                        hit_part_rects: None,
                        error: Some("Failed to initialize embedded stage".into()),
                        presented_frames: 0,
                        native_visible: false,
                        host_topmost_allowed: bridge.is_host_topmost_allowed(),
                    });
                }
            }
        };

        let client_known_revision = payload.client_known_revision;
        if payload.css_pixel_ratio.is_finite() && (0.25..=8.0).contains(&payload.css_pixel_ratio) {
            crate::set_webview_css_pixel_ratio(payload.css_pixel_ratio as f64);
        }
        let update = elaina_companion_stage::embedded::EmbeddedStageUpdate {
            owner_hwnd,
            visible: payload.visible,
            css_left: payload.css_left,
            css_top: payload.css_top,
            css_width: payload.css_width,
            css_height: payload.css_height,
            css_pixel_ratio: payload.css_pixel_ratio,
            viewport_css_width: payload.viewport_css_width,
            layout_path: payload.layout_path.map(PathBuf::from),
            mood: payload.mood,
            motion_group: payload.motion_group,
            ambient_posture: payload.ambient_posture,
            speech_text: payload.speech_text,
            mouth_open: payload.mouth_open,
            mouth_form: payload.mouth_form,
            audio_active: payload.audio_active,
            audio_wav_path: payload.audio_wav_path.map(PathBuf::from),
            audio_playback_nonce: payload.audio_playback_nonce,
            mount_epoch: payload.mount_epoch,
        };
        let reply = match tokio::task::spawn_blocking(move || {
            let reply = stage.sync(update, client_known_revision);
            if reply.outfit_revision > 0 && reply.outfit_revision != client_known_revision {
                // Reclaim peak 2560px PNG decode staging pages back to Windows once GPU upload completes.
                crate::memory_release::trim_current_process_working_set_best_effort();
            }
            reply
        })
        .await
        {
            Ok(reply) => reply,
            Err(err) => {
                return Ok(NativeMascotStageSyncReply {
                    status: "degraded".into(),
                    adapter_name: String::new(),
                    outfit_revision: 0,
                    mask_aspect: 0.66,
                    hit_rects: None,
                    hit_part_rects: None,
                    error: Some(format!("Native stage sync task failed: {err}")),
                    presented_frames: 0,
                    native_visible: false,
                    host_topmost_allowed: bridge.is_host_topmost_allowed(),
                });
            }
        };
        Ok(NativeMascotStageSyncReply {
            status: reply.status.to_string(),
            adapter_name: reply.adapter_name,
            outfit_revision: reply.outfit_revision,
            mask_aspect: reply.mask_aspect,
            hit_rects: reply.hit_rects,
            hit_part_rects: reply.hit_part_rects,
            error: reply.error,
            presented_frames: reply.presented_frames,
            native_visible: reply.native_visible,
            host_topmost_allowed: reply.host_topmost_allowed,
        })
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, bridge, payload);
        Ok(NativeMascotStageSyncReply {
            status: "unsupported".into(),
            adapter_name: String::new(),
            outfit_revision: 0,
            mask_aspect: 0.66,
            hit_rects: None,
            hit_part_rects: None,
            error: Some("Native Direct3D 11 stage is Windows-only; using Canvas 2D fallback".into()),
            presented_frames: 0,
            native_visible: false,
            host_topmost_allowed: false,
        })
    }
}

#[tauri::command]
pub fn native_mascot_stage_hide(
    bridge: tauri::State<'_, NativeStageBridge>,
    mount_epoch: Option<u64>,
) {
    bridge.hide_with_epoch(mount_epoch);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_payload_deserializes_with_and_without_mount_epoch() {
        let legacy_json = serde_json::json!({
            "visible": true,
            "css_left": 10.0,
            "css_top": 20.0,
            "css_width": 320.0,
            "css_height": 480.0,
            "css_pixel_ratio": 1.25
        });
        let legacy: NativeMascotStageSyncPayload =
            serde_json::from_value(legacy_json).expect("legacy payload without mount_epoch");
        assert!(legacy.visible);
        assert_eq!(legacy.mount_epoch, None);

        let epoch_json = serde_json::json!({
            "visible": true,
            "css_left": 10.0,
            "css_top": 20.0,
            "css_width": 320.0,
            "css_height": 480.0,
            "css_pixel_ratio": 1.25,
            "mount_epoch": 7
        });
        let with_epoch: NativeMascotStageSyncPayload =
            serde_json::from_value(epoch_json).expect("payload with mount_epoch");
        assert_eq!(with_epoch.mount_epoch, Some(7));
    }

    #[test]
    fn bridge_modal_suppression_wake_and_hide_are_safe_before_stage_start() {
        let bridge = NativeStageBridge::new();
        bridge.set_host_topmost_allowed(false);
        assert!(!bridge.is_host_topmost_allowed());
        bridge.set_host_topmost_allowed(true);
        #[cfg(target_os = "windows")]
        assert!(bridge.is_host_topmost_allowed());
        #[cfg(not(target_os = "windows"))]
        assert!(!bridge.is_host_topmost_allowed());
        bridge.set_modal_suppressed(true);
        bridge.set_modal_suppressed(false);
        bridge.wake();
        bridge.hide();
        bridge.hide_with_epoch(Some(1));
        assert!(!bridge.hit_test_screen_point(100, 100));
    }

    #[test]
    fn sync_reply_serializes_governance_telemetry_fields() {
        let reply = NativeMascotStageSyncReply {
            status: "supported".into(),
            adapter_name: "Test GPU".into(),
            outfit_revision: 2,
            mask_aspect: 0.66,
            hit_rects: None,
            hit_part_rects: None,
            error: None,
            presented_frames: 42,
            native_visible: true,
            host_topmost_allowed: false,
        };
        let value = serde_json::to_value(&reply).expect("serialize reply");
        assert_eq!(value["presented_frames"], 42);
        assert_eq!(value["native_visible"], true);
        assert_eq!(value["host_topmost_allowed"], false);
    }
}
