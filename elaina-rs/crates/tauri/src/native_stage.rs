//! Tauri bridge managing the embedded native D3D11 + DirectComposition character stage
//! behind the transparent React UI overlay (`Route 2`).
//!
//! Reports explicit `supported` / `degraded` / `unsupported` capability status and
//! gracefully degrades to WebView2 Canvas 2D on non-Windows platforms or when
//! `ELAINA_DISABLE_NATIVE_STAGE=1` is set.

use serde::{Deserialize, Serialize};
#[cfg(target_os = "windows")]
use std::path::PathBuf;
#[cfg(target_os = "windows")]
use std::sync::Mutex;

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
    stage: Mutex<Option<elaina_companion_stage::embedded::EmbeddedNativeStage>>,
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
        if let Ok(guard) = self.stage.lock() {
            if let Some(ref stage) = *guard {
                stage.hide();
            }
        }
    }

    pub fn shutdown(&self) {
        #[cfg(target_os = "windows")]
        if let Ok(mut guard) = self.stage.lock() {
            if let Some(mut stage) = guard.take() {
                stage.shutdown();
            }
        }
    }
}

fn native_stage_disabled_by_env() -> bool {
    std::env::var("ELAINA_DISABLE_NATIVE_STAGE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

#[tauri::command]
pub fn native_mascot_stage_sync(
    window: tauri::WebviewWindow,
    bridge: tauri::State<'_, NativeStageBridge>,
    payload: NativeMascotStageSyncPayload,
) -> NativeMascotStageSyncReply {
    if native_stage_disabled_by_env() {
        return NativeMascotStageSyncReply {
            status: "unsupported".into(),
            adapter_name: String::new(),
            outfit_revision: 0,
            mask_aspect: 0.66,
            hit_rects: None,
            hit_part_rects: None,
            error: Some("Disabled by ELAINA_DISABLE_NATIVE_STAGE".into()),
        };
    }

    #[cfg(target_os = "windows")]
    {
        let owner_hwnd = match window.hwnd() {
            Ok(hwnd) => hwnd.0 as isize,
            Err(err) => {
                return NativeMascotStageSyncReply {
                    status: "degraded".into(),
                    adapter_name: String::new(),
                    outfit_revision: 0,
                    mask_aspect: 0.66,
                    hit_rects: None,
                    hit_part_rects: None,
                    error: Some(format!("Unable to resolve owner HWND: {err}")),
                };
            }
        };

        let mut guard = match bridge.stage.lock() {
            Ok(g) => g,
            Err(_) => {
                return NativeMascotStageSyncReply {
                    status: "degraded".into(),
                    adapter_name: String::new(),
                    outfit_revision: 0,
                    mask_aspect: 0.66,
                    hit_rects: None,
                    hit_part_rects: None,
                    error: Some("Native stage mutex poisoned".into()),
                };
            }
        };
        if guard.is_none() {
            tracing::info!("Starting embedded native D3D11 companion character stage");
            *guard = Some(elaina_companion_stage::embedded::EmbeddedNativeStage::start());
        }
        let Some(ref stage) = *guard else {
            return NativeMascotStageSyncReply {
                status: "degraded".into(),
                adapter_name: String::new(),
                outfit_revision: 0,
                mask_aspect: 0.66,
                hit_rects: None,
                hit_part_rects: None,
                error: Some("Failed to initialize embedded stage".into()),
            };
        };

        let update = elaina_companion_stage::embedded::EmbeddedStageUpdate {
            owner_hwnd,
            visible: payload.visible,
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
        };
        let reply = stage.sync(update, payload.client_known_revision);
        NativeMascotStageSyncReply {
            status: reply.status.to_string(),
            adapter_name: reply.adapter_name,
            outfit_revision: reply.outfit_revision,
            mask_aspect: reply.mask_aspect,
            hit_rects: reply.hit_rects,
            hit_part_rects: reply.hit_part_rects,
            error: reply.error,
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, bridge, payload);
        NativeMascotStageSyncReply {
            status: "unsupported".into(),
            adapter_name: String::new(),
            outfit_revision: 0,
            mask_aspect: 0.66,
            hit_rects: None,
            hit_part_rects: None,
            error: Some("Native Direct3D 11 stage is Windows-only; using Canvas 2D fallback".into()),
        }
    }
}

#[tauri::command]
pub fn native_mascot_stage_hide(bridge: tauri::State<'_, NativeStageBridge>) {
    bridge.hide();
}
