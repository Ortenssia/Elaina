use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;

pub static TRAY_ONLINE: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformSupportSnapshot {
    pub os: String,
    pub arch: String,
    pub tauri_shell_supported: bool,
    pub webview_family: String,
    pub asset_scope_root: String,
    pub tools: HashMap<String, ToolStatus>,
    pub capabilities: HashMap<String, CapabilitySupportStatus>,
    #[serde(default)]
    pub tray_online: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolStatus {
    pub available: bool,
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilitySupportStatus {
    pub status: String, // "supported" | "degraded" | "unsupported" | "unknown"
    pub detail: String,
}
