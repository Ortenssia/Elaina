use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

pub type Result<T> = std::result::Result<T, String>;

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowDescriptor {
    pub id: String,
    pub title: String,
    pub url: String,
    pub width: f64,
    pub height: f64,
    #[serde(default = "default_true")]
    pub resizable: bool,
    #[serde(default)]
    pub transparent: bool,
    #[serde(default = "default_true")]
    pub decorations: bool,
    #[serde(default)]
    pub always_on_top: bool,
}

pub struct WindowManager {
    app_handle: AppHandle,
    managed_windows: Mutex<HashMap<String, bool>>,
}

impl WindowManager {
    pub fn new(app_handle: AppHandle) -> Self {
        Self {
            app_handle,
            managed_windows: Mutex::new(HashMap::new()),
        }
    }

    pub fn open_window(&self, descriptor: WindowDescriptor) -> Result<()> {
        let mut managed = self.managed_windows.lock().unwrap();

        // If already open, just focus it
        if let Some(window) = self.app_handle.get_webview_window(&descriptor.id) {
            let _ = window.set_focus();
            return Ok(());
        }

        let url = WebviewUrl::App("index.html".into());
        let init_script = format!("window.__ELAINA_WINDOW_ID__ = '{}';", descriptor.id);
        let mut builder = WebviewWindowBuilder::new(&self.app_handle, &descriptor.id, url)
            .initialization_script(&init_script)
            .title(&descriptor.title)
            .inner_size(descriptor.width, descriptor.height)
            .resizable(descriptor.resizable)
            .transparent(descriptor.transparent)
            .decorations(descriptor.decorations)
            .always_on_top(descriptor.always_on_top)
            .center()
            .shadow(true);

        #[cfg(target_os = "windows")]
        {
            if let Ok(mut local_data) = self.app_handle.path().app_local_data_dir() {
                local_data.push(format!("profile_{}", descriptor.id));
                builder = builder.data_directory(local_data);
            }
        }

        let window = builder.build().map_err(|e| e.to_string())?;
        let app_handle = self.app_handle.clone();
        let window_id = descriptor.id.clone();
        window.on_window_event(move |event| {
            if matches!(event, WindowEvent::Destroyed) {
                let _ = app_handle.emit_to(
                    "main",
                    "managed-window-closed",
                    serde_json::json!({ "id": window_id }),
                );
            }
        });
        managed.insert(descriptor.id.clone(), true);
        Ok(())
    }

    pub fn close_window(&self, id: &str) -> Result<()> {
        if let Some(window) = self.app_handle.get_webview_window(id) {
            let _ = window.close();
        }
        let mut managed = self.managed_windows.lock().unwrap();
        managed.remove(id);
        Ok(())
    }
}
