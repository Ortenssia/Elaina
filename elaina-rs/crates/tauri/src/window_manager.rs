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

    fn uses_native_shadow(&self) -> bool {
        // Windows gives an undecorated shadowed window a native border and
        // corner shape. Stardust already clips its own single CSS frame.
        !(matches!(self.id.as_str(), "platform" | "quick_ask")
            && self.transparent
            && !self.decorations)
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
        let is_browser = descriptor.is_elaina_browser_window();

        // If already open, focus app windows. The dedicated browser is reopened
        // so a new requested URL replaces the current page while preserving the
        // isolated profile directory.
        if let Some(window) = self.app_handle.get_webview_window(&descriptor.id) {
            if is_browser {
                let _ = window.close();
                std::thread::sleep(std::time::Duration::from_millis(120));
            } else {
                present_existing(&window, visible)?;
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
            .skip_taskbar(!visible)
            .center()
            .shadow(descriptor.uses_native_shadow());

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
            if window_id == "quick_ask" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    if let Some(window) = app_handle.get_webview_window(&window_id) {
                        let _ = window.hide();
                    }
                    return;
                }
            }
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
        // Native window operations can wait for the desktop thread. Never
        // hold this bookkeeping mutex across them: the desktop thread may
        // concurrently open Quick Ask or enumerate managed windows.
        self.managed_windows
            .lock()
            .unwrap()
            .insert(descriptor.id.clone(), true);
        Ok(())
    }

    pub fn close_window(&self, id: &str) -> Result<()> {
        if let Some(window) = self.app_handle.get_webview_window(id) {
            if id == "quick_ask" {
                return window.hide().map_err(|error| error.to_string());
            }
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
            // An explicit lifecycle shutdown must free the retained Quick Ask
            // webview; only its ordinary close control keeps the draft alive.
            if id == "quick_ask" {
                if let Some(window) = self.app_handle.get_webview_window(&id) {
                    let _ = window.destroy();
                }
                if let Ok(mut managed) = self.managed_windows.lock() {
                    managed.remove(&id);
                }
                continue;
            }
            let _ = self.close_window(&id);
        }
    }
}

trait ExistingWindow {
    fn show(&self) -> Result<()>;
    fn unminimize(&self) -> Result<()>;
    fn focus(&self) -> Result<()>;
}
impl ExistingWindow for tauri::WebviewWindow {
    fn show(&self) -> Result<()> {
        self.show().map_err(|error| error.to_string())
    }
    fn unminimize(&self) -> Result<()> {
        self.unminimize().map_err(|error| error.to_string())
    }
    fn focus(&self) -> Result<()> {
        self.set_focus().map_err(|error| error.to_string())
    }
}
fn present_existing(window: &impl ExistingWindow, visible: bool) -> Result<()> {
    if visible {
        window.show()?;
        window.unminimize()?;
        window.focus()?;
    }
    Ok(())
}

/// Background acceptance of the real native manager, independently of the
/// rendered frontend fixture. A missing local fixture page runs no app code.
#[cfg(debug_assertions)]
pub fn verify_stardust_frame(app: &AppHandle) -> Result<serde_json::Value> {
    let descriptor = WindowDescriptor {
        id: "platform".into(),
        title: "Stardust native frame fixture".into(),
        url: "stardust-native-frame-fixture.html".into(),
        width: 1000.0,
        height: 720.0,
        min_width: None,
        min_height: None,
        resizable: true,
        transparent: true,
        decorations: false,
        always_on_top: false,
    };
    let native_shadow = descriptor.uses_native_shadow();
    let manager = WindowManager::new(app.clone());
    manager.open_window_visible(descriptor, false)?;
    let window = app
        .get_webview_window("platform")
        .ok_or("Hidden Stardust frame window missing")?;
    let hidden = !window.is_visible().map_err(|error| error.to_string())?;
    let undecorated = !window.is_decorated().map_err(|error| error.to_string())?;
    let inner = window.inner_size().map_err(|error| error.to_string())?;
    let outer = window.outer_size().map_err(|error| error.to_string())?;
    // Windows shadow insets otherwise enlarge the outer rectangle. On other
    // platforms this metric is reported, without inventing Windows semantics.
    let no_native_insets = inner == outer;
    let ok = hidden
        && undecorated
        && !native_shadow
        && (!cfg!(target_os = "windows") || no_native_insets);
    if !ok {
        manager.close_window("platform")?;
        return Err(format!(
            "Stardust native frame failed: hidden={hidden}, undecorated={undecorated}, inner={inner:?}, outer={outer:?}"
        ));
    }
    // Keep the hidden window until the smoke application exits. Closing its
    // last window here could end the event loop before core acceptance runs.
    Ok(serde_json::json!({
        "method":"hidden_native_window_size", "hidden":hidden,
        "undecorated":undecorated, "native_shadow":native_shadow,
        "no_native_insets":no_native_insets,
        "inner_size":{"width":inner.width,"height":inner.height},
        "outer_size":{"width":outer.width,"height":outer.height},
        "native_shadow_control":if cfg!(any(target_os="windows",target_os="macos")) {"supported"} else {"unsupported"},
        "frontend_pixels":"verified_separately"
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn css_platform_frame_owns_only_its_native_shadow() {
        assert!(!descriptor("platform").uses_native_shadow());
        assert!(!descriptor("quick_ask").uses_native_shadow());
        assert!(descriptor("settings").uses_native_shadow());
        assert!(descriptor("provider_setup").uses_native_shadow());
        assert!(descriptor("main").uses_native_shadow());
        let mut decorated = descriptor("platform");
        decorated.decorations = true;
        assert!(decorated.uses_native_shadow());
        let mut opaque = descriptor("platform");
        opaque.transparent = false;
        assert!(opaque.uses_native_shadow());
    }

    #[test]
    fn existing_visible_requests_restore_in_order_and_hidden_requests_do_nothing() {
        #[derive(Default)]
        struct Fixture(std::cell::RefCell<Vec<&'static str>>);
        impl ExistingWindow for Fixture {
            fn show(&self) -> Result<()> {
                self.0.borrow_mut().push("show");
                Ok(())
            }
            fn unminimize(&self) -> Result<()> {
                self.0.borrow_mut().push("unminimize");
                Ok(())
            }
            fn focus(&self) -> Result<()> {
                self.0.borrow_mut().push("focus");
                Ok(())
            }
        }
        let fixture = Fixture::default();
        present_existing(&fixture, false).unwrap();
        assert!(fixture.0.borrow().is_empty());
        present_existing(&fixture, true).unwrap();
        assert_eq!(*fixture.0.borrow(), vec!["show", "unminimize", "focus"]);
    }
}
