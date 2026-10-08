use crate::infra::tool_discovery::find_command;
use crate::interface::command::AppCommand;
use crate::interface::platform::{CapabilitySupportStatus, PlatformSupportSnapshot, ToolStatus};
use crate::{AppError, Result};
use std::collections::HashMap;

impl super::super::AppRuntime {
    pub(super) fn dispatch_platform_compatibility_read(
        &self,
        scope: &str,
        _command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match scope {
            "platform_compatibility" => Some(self.platform_compatibility_snapshot()),
            // Tauri replaces this at the authorized transport boundary with
            // actual native registration results. Other transports cannot
            // infer that an OS shortcut was successfully registered.
            "global_shortcuts" => Some(Ok(serde_json::json!({"shortcuts": [{
                "id": "companion", "requested": "Ctrl+Space", "active": null,
                "state": "unsupported", "registration": "unsupported",
                "message": "当前连接没有原生快捷键注册状态，请在桌面应用中查看。"
            }]}))),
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

        let asset_scope_root = crate::infra::loader::paths::get_project_root()
            .to_string_lossy()
            .to_string();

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
            capabilities.insert(
                "desktop_capture".to_string(),
                CapabilitySupportStatus {
                    status: "supported".to_string(),
                    detail: "Windows Forms screenshot backend is active.".to_string(),
                },
            );
        } else {
            let has_gnome = find_command("gnome-screenshot").is_some();
            let has_spectacle = find_command("spectacle").is_some();
            let has_scrot = find_command("scrot").is_some();
            if has_gnome || has_spectacle || has_scrot {
                let detail = if has_gnome {
                    "gnome-screenshot backend is active."
                } else if has_spectacle {
                    "spectacle backend is active."
                } else {
                    "scrot backend is active."
                };
                capabilities.insert(
                    "desktop_capture".to_string(),
                    CapabilitySupportStatus {
                        status: "supported".to_string(),
                        detail: detail.to_string(),
                    },
                );
            } else {
                capabilities.insert(
                    "desktop_capture".to_string(),
                    CapabilitySupportStatus {
                        status: "unsupported".to_string(),
                        detail: "No screenshot utility (gnome-screenshot, spectacle, scrot) found."
                            .to_string(),
                    },
                );
            }
        }

        // Volume Control
        if cfg!(target_os = "windows") {
            capabilities.insert(
                "volume_control".to_string(),
                CapabilitySupportStatus {
                    status: "supported".to_string(),
                    detail: "Windows CoreAudio API volume control is active.".to_string(),
                },
            );
        } else {
            let has_wpctl = find_command("wpctl").is_some();
            let has_pactl = find_command("pactl").is_some();
            let has_amixer = find_command("amixer").is_some();
            if has_wpctl || has_pactl || has_amixer {
                let detail = if has_wpctl {
                    "PipeWire (wpctl) control is active."
                } else if has_pactl {
                    "PulseAudio (pactl) control is active."
                } else {
                    "ALSA (amixer) control is active."
                };
                capabilities.insert(
                    "volume_control".to_string(),
                    CapabilitySupportStatus {
                        status: "supported".to_string(),
                        detail: detail.to_string(),
                    },
                );
            } else {
                capabilities.insert(
                    "volume_control".to_string(),
                    CapabilitySupportStatus {
                        status: "unsupported".to_string(),
                        detail: "No audio backend CLI (wpctl, pactl, amixer) found.".to_string(),
                    },
                );
            }
        }

        // Environment Awareness
        if cfg!(target_os = "windows") {
            capabilities.insert(
                "environment_awareness".to_string(),
                CapabilitySupportStatus {
                    status: "supported".to_string(),
                    detail: "Windows user32 presence sensing is active.".to_string(),
                },
            );
        } else {
            let has_xdotool = find_command("xdotool").is_some();
            let has_xprintidle = find_command("xprintidle").is_some();
            if has_xdotool || has_xprintidle {
                let mut tools = Vec::new();
                if has_xdotool {
                    tools.push("xdotool");
                }
                if has_xprintidle {
                    tools.push("xprintidle");
                }
                capabilities.insert(
                    "environment_awareness".to_string(),
                    CapabilitySupportStatus {
                        status: "supported".to_string(),
                        detail: format!(
                            "X11 presence sensing active via tool(s): {}.",
                            tools.join(", ")
                        ),
                    },
                );
            } else {
                capabilities.insert(
                    "environment_awareness".to_string(),
                    CapabilitySupportStatus {
                        status: "degraded".to_string(),
                        detail: "Neither xdotool nor xprintidle was found. sniffer degraded."
                            .to_string(),
                    },
                );
            }
        }

        // MCP servers: stdio processes end with Elaina; HTTP needs nothing local.
        capabilities.insert(
            "mcp_stdio".to_string(),
            CapabilitySupportStatus {
                status: "supported".to_string(),
                detail: if cfg!(target_os = "windows") {
                    "MCP stdio servers run in a job object that ends with Elaina.".to_string()
                } else {
                    "MCP stdio servers run in their own process group.".to_string()
                },
            },
        );
        capabilities.insert(
            "mcp_http".to_string(),
            CapabilitySupportStatus {
                status: "supported".to_string(),
                detail: "MCP streamable HTTP servers are reached directly.".to_string(),
            },
        );

        // Click-Through Overlay
        if cfg!(target_os = "windows") {
            capabilities.insert(
                "click_through_overlay".to_string(),
                CapabilitySupportStatus {
                    status: "supported".to_string(),
                    detail: "Windows transparent click-through hit-test loop is active."
                        .to_string(),
                },
            );
        } else {
            capabilities.insert("click_through_overlay".to_string(), CapabilitySupportStatus {
                status: "unknown".to_string(),
                detail: "Transparency click-through is not validated under X11/Wayland on Linux yet.".to_string(),
            });
        }

        // TTS Engine Bootstrap
        if cfg!(target_os = "windows") {
            capabilities.insert(
                "tts_engines".to_string(),
                CapabilitySupportStatus {
                    status: "supported".to_string(),
                    detail: "Windows local voice engine setup is active.".to_string(),
                },
            );
        } else {
            let tts_status = crate::service::speech::tts_preflight::check_tts_engines_preflight();
            capabilities.insert("tts_engines".to_string(), tts_status);
        }

        let tray_online =
            crate::interface::platform::TRAY_ONLINE.load(std::sync::atomic::Ordering::SeqCst);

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
