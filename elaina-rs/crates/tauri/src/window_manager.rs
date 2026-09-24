use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent};

pub type Result<T> = std::result::Result<T, String>;

const APP_WEBVIEW_BROWSER_ARGS: &str = "--autoplay-policy=no-user-gesture-required";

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
    #[serde(default)]
    pub min_width: Option<f64>,
    #[serde(default)]
    pub min_height: Option<f64>,
    #[serde(default = "default_true")]
    pub resizable: bool,
    #[serde(default)]
    pub transparent: bool,
    #[serde(default = "default_true")]
    pub decorations: bool,
    #[serde(default)]
    pub always_on_top: bool,
}

impl WindowDescriptor {
    fn is_elaina_browser_window(&self) -> bool {
        self.id == "browser.elaina"
    }

    fn shares_main_webview_environment(&self) -> bool {
        !self.is_elaina_browser_window()
    }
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
        self.open_window_visible(descriptor, true)
    }

    pub(crate) fn open_window_visible(
        &self,
        descriptor: WindowDescriptor,
        visible: bool,
    ) -> Result<()> {
        let mut managed = self.managed_windows.lock().unwrap();
        let is_browser = descriptor.is_elaina_browser_window();

        // If already open, focus app windows. The dedicated browser is reopened
        // so a new requested URL replaces the current page while preserving the
        // isolated profile directory.
        if let Some(window) = self.app_handle.get_webview_window(&descriptor.id) {
            if is_browser {
                let _ = window.close();
                std::thread::sleep(std::time::Duration::from_millis(120));
            } else {
                let _ = window.set_focus();
                return Ok(());
            }
        }

        let url = if descriptor.url.starts_with("http://") || descriptor.url.starts_with("https://")
        {
            if !is_browser {
                return Err("External URLs are only allowed for browser.elaina".to_string());
            }
            WebviewUrl::External(
                Url::parse(&descriptor.url)
                    .map_err(|error| format!("Invalid browser URL: {error}"))?,
            )
        } else {
            WebviewUrl::App(descriptor.url.clone().into())
        };

        if is_browser
            && !(descriptor.url.starts_with("http://") || descriptor.url.starts_with("https://"))
        {
            return Err("browser.elaina only opens http/https URLs".to_string());
        }

        let init_script = format!("window.__ELAINA_WINDOW_ID__ = '{}';", descriptor.id);
        let mut builder = WebviewWindowBuilder::new(&self.app_handle, &descriptor.id, url)
            .initialization_script(&init_script)
            .title(&descriptor.title)
            .visible(visible)
            .focused(visible)
            .inner_size(descriptor.width, descriptor.height)
            .resizable(descriptor.resizable)
            .transparent(descriptor.transparent)
            .decorations(descriptor.decorations)
            .always_on_top(descriptor.always_on_top)
            .center()
            .shadow(true);

        // A transient/owned Settings child on all three desktop platforms.
        if descriptor.id == "provider_setup" {
            let parent = self
                .app_handle
                .get_webview_window("settings")
                .ok_or("Open Settings before configuring a provider")?;
            builder = builder.parent(&parent).map_err(|e| e.to_string())?;
        }

        if let (Some(min_width), Some(min_height)) = (descriptor.min_width, descriptor.min_height) {
            builder = builder.min_inner_size(min_width, min_height);
        }

        if descriptor.shares_main_webview_environment() {
            builder = builder.additional_browser_args(APP_WEBVIEW_BROWSER_ARGS);
        }

        #[cfg(any(target_os = "windows", target_os = "linux"))]
        {
            if descriptor.is_elaina_browser_window() {
                let profile_dir = elaina_core::infra::loader::paths::get_elaina_world_dir()
                    .join("Browser")
                    .join("elaina_profile");
                std::fs::create_dir_all(&profile_dir)
                    .map_err(|error| format!("Failed to create Elaina browser profile: {error}"))?;
                builder = builder.data_directory(profile_dir);
            }
        }

        let window = builder.build().map_err(|e| e.to_string())?;
        let app_handle = self.app_handle.clone();
        let window_id = descriptor.id.clone();
        window.on_window_event(move |event| {
            if matches!(event, WindowEvent::Destroyed) {
                if window_id == "settings" {
                    if let Some(child) = app_handle.get_webview_window("provider_setup") {
                        let _ = child.destroy();
                    }
                }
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

    pub fn close_all_windows(&self) {
        let ids = self
            .managed_windows
            .lock()
            .map(|managed| managed.keys().cloned().collect::<Vec<_>>())
            .unwrap_or_default();
        for id in ids {
            let _ = self.close_window(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::WindowDescriptor;

    fn descriptor(id: &str) -> WindowDescriptor {
        WindowDescriptor {
            id: id.to_string(),
            title: id.to_string(),
            url: format!("index.html?window={id}"),
            width: 760.0,
            height: 650.0,
            min_width: None,
            min_height: None,
            resizable: true,
            transparent: true,
            decorations: false,
            always_on_top: true,
        }
    }

    #[test]
    fn ordinary_managed_windows_share_the_main_webview_environment() {
        assert!(descriptor("browser.elaina").is_elaina_browser_window());
        assert!(!descriptor("settings").is_elaina_browser_window());
        assert!(!descriptor("platform").is_elaina_browser_window());
        assert!(!descriptor("browser.elaina").shares_main_webview_environment());
        assert!(descriptor("settings").shares_main_webview_environment());
        assert!(descriptor("platform").shares_main_webview_environment());
    }
}
