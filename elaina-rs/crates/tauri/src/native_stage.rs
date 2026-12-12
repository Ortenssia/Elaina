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
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Deserialize)]
pub struct NativeMascotStageSyncPayload {
    pub visible: bool,
    pub css_left: f32,
    pub css_top: f32,
    pub css_width: f32,
    pub css_height: f32,
    pub css_pixel_ratio: f32,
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
}

pub struct NativeStageBridge {
    #[cfg(target_os = "windows")]
    stage: Mutex<Option<Arc<elaina_companion_stage::embedded::EmbeddedNativeStage>>>,
}

impl NativeStageBridge {
    pub fn new() -> Self {
        Self {
            #[cfg(target_os = "windows")]
            stage: Mutex::new(None),
        }
    }

    pub fn hide(&self) {
        #[cfg(target_os = "windows")]
        let stage = self.stage.lock().ok().and_then(|g| g.clone());
        #[cfg(target_os = "windows")]
        if let Some(stage) = stage {
            stage.hide();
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
                });
            }
        };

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
                    });
                }
            };
            if guard.is_none() {
                tracing::info!("Starting embedded native D3D11 companion character stage");
                *guard = Some(Arc::new(
                    elaina_companion_stage::embedded::EmbeddedNativeStage::start(),
                ));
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
                    });
                }
            }
        };

        let in_place_modal_open = window
            .app_handle()
            .state::<crate::ManagedAppState>()
            .lock()
            .ok()
            .and_then(|s| s.window_manager.clone())
            .is_some_and(|wm| wm.is_in_place_modal_open());
        let client_known_revision = payload.client_known_revision;
        let update = elaina_companion_stage::embedded::EmbeddedStageUpdate {
            owner_hwnd,
            visible: payload.visible && !in_place_modal_open,
            css_left: payload.css_left,
            css_top: payload.css_top,
            css_width: payload.css_width,
            css_height: payload.css_height,
            css_pixel_ratio: payload.css_pixel_ratio,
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
        })
    }
}

#[tauri::command]
pub fn native_mascot_stage_hide(bridge: tauri::State<'_, NativeStageBridge>) {
    bridge.hide();
}
