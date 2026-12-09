use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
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
        true
    }
}

pub fn is_cloak_reusable(_id: &str) -> bool {
    false
}

fn should_hide_main_taskbar_for_window(id: &str, visible: bool) -> bool {
    id == "theater" && visible
}

fn sync_main_taskbar_visibility(app_handle: &AppHandle, skip_taskbar: bool) {
    if let Some(main) = app_handle.get_webview_window("main") {
        let _ = main.set_skip_taskbar(skip_taskbar);
    }
}

#[cfg(target_os = "windows")]
fn set_window_cloaked(window: &tauri::WebviewWindow, cloaked: bool) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
    let Ok(hwnd) = window.hwnd() else {
        return false;
    };
    let flag: i32 = if cloaked { 1 } else { 0 };
    unsafe {
        DwmSetWindowAttribute(
            HWND(hwnd.0 as _),
            DWMWA_CLOAK,
            (&flag as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        )
        .is_ok()
    }
}

#[cfg(not(target_os = "windows"))]
fn set_window_cloaked(_window: &tauri::WebviewWindow, _cloaked: bool) -> bool {
    false
}

pub struct WindowManager {
    app_handle: AppHandle,
    managed_windows: Mutex<HashMap<String, bool>>,
    cloaked_windows: Mutex<HashSet<String>>,
}

impl WindowManager {
    pub fn new(app_handle: AppHandle) -> Self {
        Self {
            app_handle,
            managed_windows: Mutex::new(HashMap::new()),
            cloaked_windows: Mutex::new(HashSet::new()),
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

        // If already open, focus app windows (uncloaking recyclable ones in <2ms).
        // The dedicated browser is reopened so a new requested URL replaces the
        // current page while preserving the isolated profile directory.
        if let Some(window) = self.app_handle.get_webview_window(&descriptor.id) {
            if is_browser {
                let _ = window.close();
                std::thread::sleep(std::time::Duration::from_millis(120));
            } else {
                if let Ok(mut cloaked) = self.cloaked_windows.lock() {
                    cloaked.remove(&descriptor.id);
                }
                let _ = set_window_cloaked(&window, false);
                present_existing(&window, visible)?;
                if should_hide_main_taskbar_for_window(&descriptor.id, visible) {
                    sync_main_taskbar_visibility(&self.app_handle, true);
                }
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
        if should_hide_main_taskbar_for_window(&descriptor.id, visible) {
            sync_main_taskbar_visibility(&self.app_handle, true);
        }
        let app_handle = self.app_handle.clone();
        let window_id = descriptor.id.clone();
        window.on_window_event(move |event| {
            if matches!(event, WindowEvent::Destroyed) {
                if window_id == "settings" {
                    if let Some(child) = app_handle.get_webview_window("provider_setup") {
                        let _ = child.destroy();
                    }
                } else if window_id == "theater" {
                    sync_main_taskbar_visibility(&app_handle, false);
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
        if is_cloak_reusable(id) {
            if let Some(window) = self.app_handle.get_webview_window(id) {
                if set_window_cloaked(&window, true) {
                    let _ = window.hide();
                    if let Ok(mut cloaked) = self.cloaked_windows.lock() {
                        cloaked.insert(id.to_string());
                    }
                    let _ = self.app_handle.emit_to(
                        "main",
                        "managed-window-closed",
                        serde_json::json!({ "id": id }),
                    );
                    return Ok(());
                }
            }
        }
        if let Some(window) = self.app_handle.get_webview_window(id) {
            let _ = window.close();
        }
        if id == "theater" {
            sync_main_taskbar_visibility(&self.app_handle, false);
        }
        if let Ok(mut cloaked) = self.cloaked_windows.lock() {
            cloaked.remove(id);
        }
        let mut managed = self.managed_windows.lock().unwrap();
        managed.remove(id);
        Ok(())
    }

    pub fn close_all_windows(&self) {
        let mut ids: HashSet<String> = self
            .managed_windows
            .lock()
            .map(|managed| managed.keys().cloned().collect())
            .unwrap_or_default();
        if let Ok(mut cloaked) = self.cloaked_windows.lock() {
            ids.extend(cloaked.drain());
        }
        if let Ok(mut managed) = self.managed_windows.lock() {
            managed.clear();
        }
        let restoring_main_taskbar = ids.contains("theater");
        for id in ids {
            if let Some(window) = self.app_handle.get_webview_window(&id) {
                let _ = set_window_cloaked(&window, false);
                let _ = window.destroy();
            }
        }
        if restoring_main_taskbar {
            sync_main_taskbar_visibility(&self.app_handle, false);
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
    fn managed_companion_windows_keep_native_shadow() {
        assert!(descriptor("settings").uses_native_shadow());
        assert!(descriptor("provider_setup").uses_native_shadow());
        assert!(descriptor("main").uses_native_shadow());
    }

    #[test]
    fn theater_window_hides_main_taskbar_only_when_visible() {
        assert!(should_hide_main_taskbar_for_window("theater", true));
        assert!(!should_hide_main_taskbar_for_window("theater", false));
        assert!(!should_hide_main_taskbar_for_window("settings", true));
        assert!(!should_hide_main_taskbar_for_window("provider_setup", true));
    }

    #[test]
    fn managed_windows_close_cleanly_to_release_webview_memory() {
        assert!(!is_cloak_reusable("theater"));
        assert!(!is_cloak_reusable("settings"));
        assert!(!is_cloak_reusable("provider_setup"));
        assert!(!is_cloak_reusable("browser.elaina"));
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
