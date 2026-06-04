use crate::interface::command::AppCommand;
use crate::interface::platform::{PlatformSupportSnapshot, ToolStatus, CapabilitySupportStatus};
use crate::infra::coding_agent::tool_discovery::find_command;
use crate::{AppError, Result};
use std::collections::HashMap;

impl super::super::AppRuntime {
    pub(super) fn dispatch_platform_compatibility_read(&self, scope: &str, _command: &AppCommand) -> Option<Result<serde_json::Value>> {
        match scope {
            "platform_compatibility" => Some(self.platform_compatibility_snapshot()),
            _ => None,
        }
    }

    fn platform_compatibility_snapshot(&self) -> Result<serde_json::Value> {
        let os = std::env::consts::OS.to_string();
        let arch = std::env::consts::ARCH.to_string();
        let tauri_shell_supported = true;

        let webview_family = if cfg!(target_os = "windows") {
            "WebView2".to_string()
        } else if cfg!(target_os = "linux") {
            "WebKitGTK".to_string()
        } else {
            "Unknown".to_string()
        };

        let asset_scope_root = crate::infra::loader::paths::get_project_root().to_string_lossy().to_string();

        let mut tools = HashMap::new();
        for tool_name in &["git", "python", "npm", "cargo"] {
            let (available, path) = match find_command(tool_name) {
                Some(path) => (true, Some(path.to_string_lossy().to_string())),
                None => (false, None),
            };
            tools.insert(tool_name.to_string(), ToolStatus { available, path });
        }

        let mut capabilities = HashMap::new();

        // Desktop Capture
        if cfg!(target_os = "windows") {
            capabilities.insert("desktop_capture".to_string(), CapabilitySupportStatus {
                status: "supported".to_string(),
                detail: "Windows Forms screenshot backend is active.".to_string(),
            });
        } else {
            capabilities.insert("desktop_capture".to_string(), CapabilitySupportStatus {
                status: "unsupported".to_string(),
                detail: "Desktop capture portal/tool fallbacks are not implemented on Linux yet.".to_string(),
            });
        }

        // Volume Control
        if cfg!(target_os = "windows") {
            capabilities.insert("volume_control".to_string(), CapabilitySupportStatus {
                status: "supported".to_string(),
                detail: "Windows Wscript.Shell SendKeys volume control is active.".to_string(),
            });
        } else {
            capabilities.insert("volume_control".to_string(), CapabilitySupportStatus {
                status: "unsupported".to_string(),
                detail: "PipeWire/PulseAudio volume controls are not implemented on Linux yet.".to_string(),
            });
        }

        // Environment Awareness
        if cfg!(target_os = "windows") {
            capabilities.insert("environment_awareness".to_string(), CapabilitySupportStatus {
                status: "supported".to_string(),
                detail: "Windows user32 presence sensing is active.".to_string(),
            });
        } else {
            capabilities.insert("environment_awareness".to_string(), CapabilitySupportStatus {
                status: "unsupported".to_string(),
                detail: "X11/Wayland environment awareness is not implemented on Linux yet.".to_string(),
            });
        }

        // Click-Through Overlay
        if cfg!(target_os = "windows") {
            capabilities.insert("click_through_overlay".to_string(), CapabilitySupportStatus {
                status: "supported".to_string(),
                detail: "Windows transparent click-through hit-test loop is active.".to_string(),
            });
        } else {
            capabilities.insert("click_through_overlay".to_string(), CapabilitySupportStatus {
                status: "unknown".to_string(),
                detail: "Transparency click-through is not validated under X11/Wayland on Linux yet.".to_string(),
            });
        }

        // TTS Engine Bootstrap
        if cfg!(target_os = "windows") {
            capabilities.insert("tts_engines".to_string(), CapabilitySupportStatus {
                status: "supported".to_string(),
                detail: "Windows local voice engine setup is active.".to_string(),
            });
        } else {
            capabilities.insert("tts_engines".to_string(), CapabilitySupportStatus {
                status: "unsupported".to_string(),
                detail: "Linux voice engine setup and preflight checks are not implemented yet.".to_string(),
            });
        }

        let tray_online = crate::interface::platform::TRAY_ONLINE.load(std::sync::atomic::Ordering::SeqCst);

        let snapshot = PlatformSupportSnapshot {
            os,
            arch,
            tauri_shell_supported,
            webview_family,
            asset_scope_root,
            tools,
            capabilities,
            tray_online,
        };

        serde_json::to_value(snapshot).map_err(AppError::from)
    }
}
