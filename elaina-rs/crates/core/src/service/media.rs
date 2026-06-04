use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use futures::future::BoxFuture;
use serde_json::{json, Value};

use crate::interface::{
    AppObject, Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind, CapabilityOutput,
    ObjectMetadata, ObjectType,
};
use crate::Result;

pub struct DesktopCaptureCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl DesktopCaptureCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.desktop_capture",
                ObjectType::Capability,
                "Desktop Capture Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.desktop_capture".into(),
                kind: CapabilityKind::DesktopCapture,
                name: "Desktop Capture".into(),
                input_schema: json!({ "type": "object" }),
                output_schema: json!({
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" }
                    }
                }),
                description: "Capture the current desktop to an image file.".into(),
                extra: json!({
                    "source": "system.vision",
                    "sensitivity": "dangerous",
                    "owner_layer": "service",
                    "owner_path": "service/media",
                    "ui_category": "vision",
                    "agent_usable": false,
                    "requires_grant": true,
                    "execution_model": "sync",
                }),
            },
        }
    }

    pub fn capture(&self) -> Result<String> {
        #[cfg(target_os = "windows")]
        {
            run_powershell_desktop_capture()
        }
        #[cfg(not(target_os = "windows"))]
        {
            run_linux_desktop_capture()
        }
    }
}

impl Default for DesktopCaptureCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for DesktopCaptureCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for DesktopCaptureCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, _input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let path = self.capture()?;
            Ok(CapabilityOutput {
                payload: json!({ "path": path }),
                artifacts: vec![path],
            })
        })
    }
}

pub struct CameraCaptureCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl CameraCaptureCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.camera_capture",
                ObjectType::Capability,
                "Camera Capture Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.camera_capture".into(),
                kind: CapabilityKind::CameraCapture,
                name: "Camera Capture".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["data_url"],
                    "properties": {
                        "data_url": { "type": "string" }
                    }
                }),
                output_schema: json!({
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" }
                    }
                }),
                description: "Persist a camera frame data URL to an image file.".into(),
                extra: json!({
                    "source": "system.vision",
                    "sensitivity": "dangerous",
                    "owner_layer": "service",
                    "owner_path": "service/media",
                    "ui_category": "vision",
                    "agent_usable": false,
                    "requires_grant": true,
                    "execution_model": "sync",
                }),
            },
        }
    }

    pub fn save_frame(&self, data_url: &str) -> Result<String> {
        let comma = data_url
            .find(',')
            .ok_or_else(|| crate::AppError::Parse("Invalid data URL".into()))?;
        let header = &data_url[..comma];
        let data = &data_url[comma + 1..];
        let ext = if header.contains("image/jpeg") {
            "jpg"
        } else {
            "png"
        };
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|e| crate::AppError::Parse(e.to_string()))?;

        let out_dir = capture_dir()?;
        let path = out_dir.join(format!("camera_{}.{}", unix_ms(), ext));
        std::fs::write(&path, bytes)?;
        Ok(path.to_string_lossy().to_string())
    }
}

impl Default for CameraCaptureCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for CameraCaptureCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for CameraCaptureCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let data_url = input
                .payload
                .get("data_url")
                .and_then(Value::as_str)
                .ok_or_else(|| crate::AppError::Parse("Missing 'data_url' in payload".into()))?;
            let path = self.save_frame(data_url)?;
            Ok(CapabilityOutput {
                payload: json!({ "path": path }),
                artifacts: vec![path],
            })
        })
    }
}

#[cfg(target_os = "windows")]
fn run_powershell_desktop_capture() -> Result<String> {
    let out_dir = capture_dir()?;
    let path = out_dir.join(format!("desktop_{}.png", unix_ms()));
    let path_str = path.to_string_lossy().replace('\\', "\\\\");
    let script = format!(
        r#"Add-Type -AssemblyName System.Windows.Forms;
Add-Type -AssemblyName System.Drawing;
$bounds = [System.Windows.Forms.SystemInformation]::VirtualScreen;
$bmp = New-Object System.Drawing.Bitmap $bounds.Width, $bounds.Height;
$graphics = [System.Drawing.Graphics]::FromImage($bmp);
$graphics.CopyFromScreen($bounds.Left, $bounds.Top, 0, 0, $bounds.Size);
$bmp.Save("{path_str}", [System.Drawing.Imaging.ImageFormat]::Png);
$graphics.Dispose();
$bmp.Dispose();"#
    );

    let mut cmd = Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        &script,
    ]);

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }

    let output = cmd.output()?;
    if !output.status.success() {
        return Err(crate::AppError::Other(
            String::from_utf8_lossy(&output.stderr).to_string(),
        ));
    }
    Ok(path.to_string_lossy().to_string())
}

fn capture_dir() -> Result<PathBuf> {
    let dir = crate::infra::loader::paths::get_project_root()
        .join(".cache")
        .join("elaina-rs")
        .join("captures");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn unix_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

#[cfg(not(target_os = "windows"))]
fn run_linux_desktop_capture() -> Result<String> {
    use crate::infra::coding_agent::tool_discovery::find_command;
    let out_dir = capture_dir()?;
    let path = out_dir.join(format!("desktop_{}.png", unix_ms()));
    let path_str = path.to_string_lossy().to_string();

    // 1. Try gnome-screenshot
    if find_command("gnome-screenshot").is_some() {
        let mut cmd = Command::new("gnome-screenshot");
        cmd.args(["-f", &path_str]);
        if let Ok(output) = cmd.output() {
            if output.status.success() {
                return Ok(path_str);
            }
        }
    }

    // 2. Try spectacle (KDE)
    if find_command("spectacle").is_some() {
        let mut cmd = Command::new("spectacle");
        cmd.args(["-b", "-n", "-o", &path_str]);
        if let Ok(output) = cmd.output() {
            if output.status.success() {
                return Ok(path_str);
            }
        }
    }

    // 3. Try scrot (Generic X11 fallback)
    if find_command("scrot").is_some() {
        let mut cmd = Command::new("scrot");
        cmd.arg(&path_str);
        if let Ok(output) = cmd.output() {
            if output.status.success() {
                return Ok(path_str);
            }
        }
    }

    Err(crate::AppError::Unsupported(
        "No supported desktop capture utility found. Please install 'gnome-screenshot', 'spectacle', or 'scrot'.".into()
    ))
}
